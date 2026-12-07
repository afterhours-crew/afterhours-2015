# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Check the behaviour specs under specs/ (format: specs/README.md).

    uv run --offline tools/specs/check_specs.py [--root DIR] [--source DIR]
                                                [--guard GIT-REF]

The guard always runs against the default branch (origin/main); --guard
names one more ref to compare with. It cannot be switched off.

Errors (exit code 1), each printed as `CODE path:line: text`:

  E-STATUS        the file does not start with a Status header
  E-FILE          a file under specs/ that is neither .feature nor .md
  E-NONE          there is no .feature file under specs/ at all
  E-TAG           a tag that is not an ID, a status tag, @gated or @code-differs
  E-GATED         @gated without every named test being gated, or the reverse
  E-ID            a scenario has no ID tag, or a malformed one
  E-DUP           two scenarios share an ID
  E-EVIDENCE      a scenario has no `# Evidence [LABEL]:` comment, or one with no text
  E-LABEL         the evidence names no label, or an unknown one
  E-TESTS         no `# Tests:` comment, or it disagrees with the status tag
                  (story cases alone do not make a scenario tested)
  E-ASSERTS       a named test has no line saying what it asserts
  E-TEST-MISSING  a named test is not in the source tree
  E-DIFFERS       @code-differs without a `# Code differs:` line, or the reverse
  E-STEPS         a scenario has no Then step
  E-GUARD         a file APPROVED at the ref differs from the ref; or a file
                  is APPROVED now and was not at the ref (a new stamp: only the
                  human owner's merge makes it valid); or a file is APPROVED
                  and there is no origin/main to compare it with

It then prints, per feature: scenarios, tested, @partial, @untested,
@not-built, @code-differs, @gated (proven by gated tests only), and the
tests in the feature's modules (`# Modules:` header) that no scenario
names. Standard library only; it runs no build and no test.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

LABELS = ("TRACED", "OBSERVED", "INFERRED", "CONSTRUCTED")
STATUS_TAGS = ("@partial", "@untested", "@not-built")
MODIFIER_TAGS = ("@code-differs", "@gated")
GUARD_REF = "origin/main"
STATUS_RE = re.compile(r"^# Status: (DRAFT \(not approved\)|APPROVED \d{4}-\d{2}-\d{2})\s*$")
# A Markdown page shows its status as a bold first line, not as a heading.
MD_STATUS_RE = re.compile(r"^\*\*Status: (DRAFT \(not approved\)|APPROVED \d{4}-\d{2}-\d{2})\*\*\s*$")
ID_RE = re.compile(r"^@[A-Z]{2,6}(-[A-Z0-9]{2,8})+-\d{3}$")
EVIDENCE_RE = re.compile(r"^#\s*Evidence\b\s*(\[([^\]]*)\])?\s*:?(.*)$")
TESTS_RE = re.compile(r"^#\s*Tests\s*:(.*)$")
DIFFERS_RE = re.compile(r"^#\s*Code differs\s*:(.*)$")
MODULES_RE = re.compile(r"^#\s*Modules\s*:(.*)$")
ENTRY_RE = re.compile(r"^#\s+-\s+(.*)$")
SCENARIO_RE = re.compile(r"^\s*(Scenario Outline|Scenario Template|Scenario|Example)\s*:\s*(.*)$")
TEST_PATH_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_\-]*(::[A-Za-z_][A-Za-z0-9_]*)+$")
GATED_RE = re.compile(r"\[gated:\s*([^\]]+)\]")


@dataclass
class Proof:
    kind: str  # "test" or "story"
    name: str
    line: int
    gated: bool = False
    asserts: list[str] = field(default_factory=list)


@dataclass
class Scenario:
    path: str
    line: int
    title: str
    tags: list[str]
    ids: list[str]
    evidence: bool = False
    evidence_text: str = ""
    labels: list[str] = field(default_factory=list)
    tests_comment: bool = False
    tests_none: bool = False
    proofs: list[Proof] = field(default_factory=list)
    differs: bool = False
    has_then: bool = False

    @property
    def status(self) -> str:
        for tag in STATUS_TAGS:
            if tag in self.tags:
                return tag
        return "tested"

    @property
    def gated_only(self) -> bool:
        """Every named Rust test runs its checks only with private data."""
        tests = [p for p in self.proofs if p.kind == "test"]
        return bool(tests) and all(p.gated for p in tests)


@dataclass
class Feature:
    path: str
    status: str | None
    modules: list[str]
    scenarios: list[Scenario]


@dataclass
class Error:
    code: str
    path: str
    line: int
    text: str

    def __str__(self) -> str:
        return f"{self.code} {self.path}:{self.line}: {self.text}"


def parse_feature(path: str, text: str) -> tuple[Feature, list[Error]]:
    """One .feature file: its header, its scenarios and its format errors."""
    errors: list[Error] = []
    lines = text.splitlines()
    status = None
    if lines and (m := STATUS_RE.match(lines[0])):
        status = m.group(1)
    else:
        errors.append(Error("E-STATUS", path, 1,
                            "first line must be '# Status: DRAFT (not approved)' or '# Status: APPROVED <YYYY-MM-DD>'"))
    modules: list[str] = []
    scenarios: list[Scenario] = []
    block: list[tuple[int, str]] = []  # the comment lines right above
    tags: list[str] = []
    current: Scenario | None = None
    for number, raw in enumerate(lines, 1):
        line = raw.strip()
        if m := MODULES_RE.match(line):
            if current is None and not scenarios:
                modules += [p.strip() for p in m.group(1).split(",") if p.strip()]
                continue
        if not line:
            if not tags:
                block = []
            continue
        if line.startswith("#"):
            if current is not None and not tags:
                current = None
            block.append((number, line))
            continue
        if line.startswith("@"):
            current = None
            tags += line.split()
            continue
        if m := SCENARIO_RE.match(raw):
            current = Scenario(path, number, m.group(2).strip(), tags, [t for t in tags if ID_RE.match(t)])
            read_comment(current, block, errors)
            check_scenario_head(current, errors)
            scenarios.append(current)
            block, tags = [], []
            continue
        block, tags = [], []
        if current is not None and re.match(r"^(Then)\b", line):
            current.has_then = True
    for s in scenarios:
        if not s.has_then:
            errors.append(Error("E-STEPS", path, s.line, f"scenario '{s.title}' has no Then step"))
    return Feature(path, status, modules, scenarios), errors


def read_comment(s: Scenario, block: list[tuple[int, str]], errors: list[Error]) -> None:
    """The Evidence, Tests and Code differs sections of the comment block
    right above a scenario's tags."""
    section = None
    proof: Proof | None = None
    for number, line in block:
        if m := EVIDENCE_RE.match(line):
            section, proof = "evidence", None
            s.evidence = True
            found = [p.strip() for p in re.split(r"[,+/]", m.group(2) or "") if p.strip()]
            for label in found:
                if label not in LABELS:
                    errors.append(Error("E-LABEL", s.path, number,
                                        f"unknown label '{label}' (one of {', '.join(LABELS)})"))
            s.labels += [label for label in found if label in LABELS]
            s.evidence_text += m.group(3).strip()
            continue
        if m := TESTS_RE.match(line):
            section, proof = "tests", None
            s.tests_comment = True
            if m.group(1).strip().lower().startswith("none"):
                s.tests_none = True
            continue
        if DIFFERS_RE.match(line):
            section, proof = "differs", None
            s.differs = True
            continue
        if section == "evidence":
            s.evidence_text += line.lstrip("#").strip()
        if section != "tests":
            continue
        if m := ENTRY_RE.match(line):
            entry = m.group(1).strip()
            gated = bool(GATED_RE.search(entry))
            entry = GATED_RE.sub("", entry).strip()
            if entry.lower().startswith("story:"):
                proof = Proof("story", entry[6:].strip(), number, gated)
            else:
                name = entry.split()[0] if entry else ""
                proof = Proof("test", name, number, gated)
                if not TEST_PATH_RE.match(name):
                    errors.append(Error("E-TEST-MISSING", s.path, number,
                                        f"'{name}' is not a full test path (crate::module::...::test_fn)"))
            s.proofs.append(proof)
        elif proof is not None:
            proof.asserts.append(line.lstrip("#").strip())


def check_scenario_head(s: Scenario, errors: list[Error]) -> None:
    name = f"scenario '{s.title}'"
    if not s.ids:
        odd = [t for t in s.tags if t not in STATUS_TAGS and t != "@code-differs"]
        hint = f" (malformed: {' '.join(odd)}; want @AREA-GROUP-001)" if odd else ""
        errors.append(Error("E-ID", s.path, s.line, f"{name} has no ID tag{hint}"))
    elif len(s.ids) > 1:
        errors.append(Error("E-ID", s.path, s.line, f"{name} has more than one ID tag: {' '.join(s.ids)}"))
    if s.ids:
        for tag in s.tags:
            if tag not in s.ids and tag not in STATUS_TAGS and tag not in MODIFIER_TAGS:
                errors.append(Error("E-TAG", s.path, s.line,
                                    f"{name}: unknown tag '{tag}' (one ID, {', '.join(STATUS_TAGS + MODIFIER_TAGS)})"))
    if not s.evidence:
        errors.append(Error("E-EVIDENCE", s.path, s.line, f"{name} has no '# Evidence [LABEL]:' comment above its tags"))
    elif not s.labels:
        errors.append(Error("E-LABEL", s.path, s.line, f"{name}: the evidence names no label ({', '.join(LABELS)})"))
    elif not s.evidence_text:
        errors.append(Error("E-EVIDENCE", s.path, s.line, f"{name}: the evidence comment has a label and no text"))
    status = [t for t in STATUS_TAGS if t in s.tags]
    if len(status) > 1:
        errors.append(Error("E-TESTS", s.path, s.line, f"{name} carries more than one of {' '.join(STATUS_TAGS)}"))
    if not s.tests_comment:
        errors.append(Error("E-TESTS", s.path, s.line, f"{name} has no '# Tests:' comment ('# Tests: none' when untested)"))
    elif s.status in ("@untested", "@not-built"):
        if s.proofs:
            errors.append(Error("E-TESTS", s.path, s.line, f"{name} is {s.status} but names tests"))
    elif not s.proofs:
        errors.append(Error("E-TESTS", s.path, s.line,
                            f"{name} names no test: tag it @untested (or @not-built) and write '# Tests: none'"))
    elif s.status == "tested" and not any(p.kind == "test" for p in s.proofs):
        errors.append(Error("E-TESTS", s.path, s.line,
                            f"{name} names story cases only, which the checker cannot verify: tag it @partial"))
    if s.status in ("tested", "@partial") and s.gated_only != ("@gated" in s.tags):
        errors.append(Error("E-GATED", s.path, s.line,
                            f"{name}: @gated goes on a scenario exactly when every test it names is [gated: ...]"))
    elif s.status in ("@untested", "@not-built") and "@gated" in s.tags:
        errors.append(Error("E-GATED", s.path, s.line, f"{name} is {s.status}: @gated does not apply"))
    for p in s.proofs:
        if not any(a for a in p.asserts):
            errors.append(Error("E-ASSERTS", s.path, p.line, f"'{p.name}' has no line saying what it asserts"))
    if ("@code-differs" in s.tags) != s.differs:
        errors.append(Error("E-DIFFERS", s.path, s.line,
                            f"{name}: @code-differs and a '# Code differs:' line go together"))


# --- the source tree's tests -------------------------------------------------

MOD_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{")
FN_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)")
TEST_ATTR_RE = re.compile(r"^\s*#\[\s*(?:[A-Za-z_][A-Za-z0-9_]*::)*test\b")
STRING_RE = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)\'')


def file_module(crate_dir: Path, file: Path) -> list[str] | None:
    """The module path a Rust file stands for: the crate's directory name,
    then the path below src/ (tests/<file> for an integration test)."""
    parts = list(file.relative_to(crate_dir).with_suffix("").parts)
    if parts[0] == "src":
        parts = parts[1:]
    elif parts[0] not in ("tests", "benches", "examples"):
        return None
    if parts and parts[-1] in ("mod", "lib", "main"):
        parts = parts[:-1]
    return [crate_dir.name, *parts]


def rust_tests(source: Path) -> set[str]:
    """Every `#[test]` function under <source>/crates, as
    crate-dir::module::...::fn (inline `mod name { }` blocks included)."""
    found: set[str] = set()
    crates = source / "crates"
    if not crates.is_dir():
        return found
    for crate_dir in sorted(p for p in crates.iterdir() if p.is_dir()):
        for file in sorted(crate_dir.rglob("*.rs")):
            if "target" in file.relative_to(crate_dir).parts:
                continue
            base = file_module(crate_dir, file)
            if base is None:
                continue
            try:
                text = file.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            if "#[" not in text:
                continue
            depth = 0
            inline: list[tuple[str, int]] = []
            pending = False
            for raw in text.splitlines():
                code = STRING_RE.sub('""', raw).split("//", 1)[0]
                if TEST_ATTR_RE.match(code):
                    pending = True
                elif pending and (m := FN_RE.match(code)):
                    found.add("::".join([*base, *(n for n, _ in inline), m.group(1)]))
                    pending = False
                if m := MOD_RE.match(code):
                    inline.append((m.group(1), depth))
                depth += code.count("{") - code.count("}")
                while inline and depth <= inline[-1][1]:
                    inline.pop()
    return found


# --- the checks over all features --------------------------------------------

def load(root: Path) -> tuple[list[Feature], list[Error]]:
    features, errors = [], []
    specs = root / "specs"
    for file in sorted(p for p in specs.rglob("*") if p.is_file()) if specs.is_dir() else []:
        rel = file.relative_to(root).as_posix()
        if file.suffix == ".md":
            if file_status(file.read_bytes(), rel) is None:
                errors.append(Error("E-STATUS", rel, 1,
                                    "first line must be '**Status: DRAFT (not approved)**' or '**Status: APPROVED <YYYY-MM-DD>**'"))
            continue
        if file.suffix != ".feature":
            errors.append(Error("E-FILE", rel, 1, "not a .feature or .md file: a spec is specs/<area>/<feature>.feature"))
            continue
        feature, errs = parse_feature(rel, file.read_text(encoding="utf-8"))
        features.append(feature)
        errors += errs
    if not features:
        errors.append(Error("E-NONE", "specs", 0, f"no .feature file under {specs}"))
    return features, errors


def file_status(data: bytes, name: str) -> str | None:
    """The status on a spec file's first line, or None."""
    first = data.split(b"\n", 1)[0].decode("utf-8", errors="replace")
    m = STATUS_RE.match(first) or (MD_STATUS_RE.match(first) if name.endswith(".md") else None)
    return m.group(1) if m else None


def check(root: Path, source: Path) -> tuple[list[Feature], list[Error], set[str]]:
    features, errors = load(root)
    seen: dict[str, Scenario] = {}
    for f in features:
        for s in f.scenarios:
            for ident in s.ids:
                if ident in seen:
                    first = seen[ident]
                    errors.append(Error("E-DUP", s.path, s.line,
                                        f"{ident} is already used at {first.path}:{first.line}"))
                else:
                    seen[ident] = s
    tests = rust_tests(source)
    for f in features:
        for s in f.scenarios:
            for p in s.proofs:
                if p.kind == "test" and TEST_PATH_RE.match(p.name) and p.name not in tests:
                    errors.append(Error("E-TEST-MISSING", s.path, p.line,
                                        f"test '{p.name}' is not in {source}/crates"))
    return features, errors, tests


def git(root: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True)


def guard(root: Path, ref: str) -> tuple[list[Error], list[str]]:
    """Errors for every file under specs/ that is APPROVED at `ref` and
    differs from it now, and for every file that is APPROVED now and was
    not at `ref` (a stamp nobody but the human owner can make valid); and
    every specs/ change against `ref`, for the human who has to approve
    them."""
    errors: list[Error] = []
    listed = git(root, "ls-tree", "-r", "--name-only", "-z", ref, "--", "specs")
    if listed.returncode != 0:
        return [Error("E-GUARD", "specs", 0, f"cannot read git ref '{ref}': {listed.stderr.decode().strip()}")], []
    approved_at_ref: set[str] = set()
    for name in [n for n in listed.stdout.decode().split("\0") if n]:
        old = git(root, "show", f"{ref}:./{name}").stdout
        status = file_status(old, name)
        if not (status and status.startswith("APPROVED")):
            continue
        approved_at_ref.add(name)
        now = root / name
        if not now.is_file():
            errors.append(Error("E-GUARD", name, 1, f"{status} at {ref}, now deleted or moved"))
        elif now.read_bytes() != old:
            errors.append(Error("E-GUARD", name, 1, f"{status} at {ref}, changed since"))
    specs = root / "specs"
    for file in sorted(p for p in specs.rglob("*") if p.is_file()) if specs.is_dir() else []:
        name = file.relative_to(root).as_posix()
        status = file_status(file.read_bytes(), name)
        if status and status.startswith("APPROVED") and name not in approved_at_ref:
            errors.append(Error("E-GUARD", name, 1,
                                f"says {status} but is not APPROVED at {ref}: the stamp is valid only once "
                                f"the human owner has merged it"))
    changes: list[str] = []
    diff = git(root, "diff", "--name-status", ref, "--", "specs").stdout.decode()
    changes += [line for line in diff.splitlines() if line.strip()]
    new = git(root, "ls-files", "--others", "--exclude-standard", "--", "specs").stdout.decode()
    changes += [f"?\t{line}" for line in new.splitlines() if line.strip()]
    return errors, changes


def report(features: list[Feature], tests: set[str]) -> list[str]:
    named = {p.name for f in features for s in f.scenarios for p in s.proofs if p.kind == "test"}
    out: list[str] = []
    total = dict.fromkeys(("scenarios", "tested", "@partial", "@untested", "@not-built", "@code-differs", "gated"), 0)
    for f in features:
        counts = dict.fromkeys(total, 0)
        for s in f.scenarios:
            counts["scenarios"] += 1
            if not (s.status == "tested" and "@gated" in s.tags):
                counts[s.status] += 1  # proven by gated tests only is not "tested"
            if "@code-differs" in s.tags:
                counts["@code-differs"] += 1
            if "@gated" in s.tags:
                counts["gated"] += 1
        for key in total:
            total[key] += counts[key]
        out.append(f"{f.path}  [{f.status or 'NO STATUS'}]")
        out.append("  scenarios {scenarios}: tested {tested}, @partial {@partial}, @untested {@untested}, "
                   "@not-built {@not-built}; @code-differs {@code-differs}; @gated (proven by gated tests only) {gated}"
                   .format(**counts))
        if not f.modules:
            out.append("  no '# Modules:' header: unnamed tests not listed")
            continue
        unnamed = sorted(t for t in tests
                         if t not in named and any(t.startswith(m + "::") for m in f.modules))
        inside = sum(1 for t in tests if any(t.startswith(m + "::") for m in f.modules))
        out.append(f"  modules {', '.join(f.modules)}: {inside} tests, {len(unnamed)} named by no scenario")
        out += [f"    unnamed: {t}" for t in unnamed]
    out.append("TOTAL  features {n}: scenarios {scenarios}, tested {tested}, @partial {@partial}, "
               "@untested {@untested}, @not-built {@not-built}; @code-differs {@code-differs}; gated only {gated}"
               .format(n=len(features), **total))
    return out


def main(argv: list[str] | None = None) -> int:
    here = Path(__file__).resolve().parents[2]
    ap = argparse.ArgumentParser(description="Check the behaviour specs under specs/.")
    ap.add_argument("--root", type=Path, default=here, help="the repository holding specs/ (default: this one)")
    ap.add_argument("--source", type=Path, default=None, help="the tree whose crates/ hold the tests (default: --root)")
    ap.add_argument("--guard", metavar="GIT-REF", default=None,
                    help=f"one more ref to guard against, besides {GUARD_REF} (which is always used when it exists)")
    args = ap.parse_args(argv)
    root = args.root.resolve()
    source = (args.source or root).resolve()
    features, errors, tests = check(root, source)
    refs = [GUARD_REF] if git(root, "rev-parse", "--verify", "-q", GUARD_REF + "^{commit}").returncode == 0 else []
    if args.guard and args.guard not in refs:
        refs.append(args.guard)
    listings: list[tuple[str, list[str]]] = []
    for ref in refs:
        guard_errors, changes = guard(root, ref)
        errors += guard_errors
        listings.append((ref, changes))
    if GUARD_REF not in refs:
        for f in features:
            if f.status and f.status.startswith("APPROVED"):
                errors.append(Error("E-GUARD", f.path, 1,
                                    f"{f.status}, and there is no {GUARD_REF} here to compare it with"))
    for line in report(features, tests):
        print(line)
    if GUARD_REF not in refs:
        print(f"guard: no {GUARD_REF} in this repository; an APPROVED file is an error here")
    for ref, changes in listings:
        print(f"specs/ changes against {ref} (each needs the human owner's approval): {len(changes)}")
        for line in changes:
            print(f"  {line}")
    print(f"errors: {len(errors)}")
    for e in errors:
        print(f"  {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
