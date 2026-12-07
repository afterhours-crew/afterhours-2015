#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Check the behaviour specs under specs/ and their links from the tests.

    uv run --offline tools/specs/check_specs.py            check everything, print the coverage
    uv run --offline tools/specs/check_specs.py -v         also list the scenarios no test proves
    uv run --offline tools/specs/check_specs.py --stamp F  mark F approved (only on the owner's word)

A spec file holds behaviour only. A test says which scenario it proves with a comment above it:

    // Spec: PUR-ESC-004
    // Spec: PUR-ESC-005 (partly: what the test does not assert)

The rules are in specs/README.md.
"""
import argparse
import datetime
import hashlib
import os
import pathlib
import re
import subprocess
import sys

STATUS = re.compile(r"^# Status: (DRAFT \(not approved\)|APPROVED (\d{4}-\d{2}-\d{2}) ([0-9a-f]{16}))$")
ID = re.compile(r"^[A-Z][A-Z0-9]*(-[A-Z0-9]+)+-\d{3}$")
LABELS = {"TRACED", "OBSERVED", "INFERRED", "CONSTRUCTED"}
EVIDENCE = re.compile(r"^\s*# Evidence \[([A-Z, ]+)\]:\s*\S")
SCENARIO = re.compile(r"^\s*Scenario( Outline)?:")
TABLE_CELL = re.compile(r"((?:\\.|[^|\\])*)\|")
PLACEHOLDER = re.compile(r"<([^\s<>][^<>\n]*?)>")
CITE = re.compile(r"^\s*// Spec: (\S+?)(?: \((partly): [^\s)].*\))?\s*$")
TEST_ATTR = re.compile(r"^\s*#\[(\w+::)*test\b")
FN = re.compile(r"^\s*(pub(\(\w+\))? )?(async )?fn (\w+)")
COMMENT_DELIMITER = re.compile(r"/\*|\*/")


def fingerprint(date, text):
    """Fingerprint of the approval date and everything after the status line."""
    body = text.split("\n", 1)[1] if "\n" in text else ""
    return hashlib.sha256((date + "\n" + body).encode()).hexdigest()[:16]


def check_examples(body, outline, title, where, errors):
    """Validate each Examples table and return the scenario steps before it."""
    starts = [i for i, line in enumerate(body) if line.startswith("Examples:")]
    if not starts:
        if outline:
            errors.append(f"{where} Scenario Outline needs Examples:")
        return body
    steps = body[:starts[0]]
    if not outline:
        errors.append(f"{where} Examples: belongs to a Scenario Outline")
        return steps
    required = set(PLACEHOLDER.findall("\n".join([title, *steps])))
    for start, end in zip(starts, starts[1:] + [len(body)]):
        table = body[start + 1:end]
        if len(table) < 2:
            errors.append(f"{where} each Examples: needs a header and at least one row")
            continue
        columns = []
        for i, line in enumerate(table):
            # A Gherkin table can escape a pipe inside a cell.
            raw = TABLE_CELL.findall(line[1:])
            if not raw or "|" + "".join(cell + "|" for cell in raw) != line:
                errors.append(f"{where} expected a pipe-delimited row in Examples: {line}")
                break
            cells = [cell.strip() for cell in raw]
            if i == 0:
                columns = cells
                if "" in columns:
                    errors.append(f"{where} empty column name in Examples:")
                if len(set(columns)) != len(columns):
                    errors.append(f"{where} duplicate column name in Examples:")
                for missing in sorted(required.difference(columns)):
                    errors.append(f"{where} Examples: has no column for <{missing}>")
            elif len(cells) != len(columns):
                errors.append(f"{where} expected {len(columns)} cells in Examples: {line}")
            elif "" in cells:
                errors.append(f"{where} empty example value in {line}")
    return steps


def parse_spec(text, rel, errors):
    """Return (status, {id: title}) for one feature file."""
    lines = text.split("\n")
    status = STATUS.match(lines[0])
    if not status:
        errors.append(f"{rel}:1 first line must be '# Status: DRAFT (not approved)' or '# Status: APPROVED <date> <hash>'")
    elif status.group(2):
        try:
            datetime.date.fromisoformat(status.group(2))
        except ValueError:
            errors.append(f"{rel}:1 invalid approval date {status.group(2)}")
        if status.group(3) != fingerprint(status.group(2), text):
            errors.append(f"{rel} changed after it was approved: ask the owner (do not re-stamp it yourself)")
    if len([line for line in lines if re.fullmatch(r"\s*Feature:\s*\S.*", line)]) != 1:
        errors.append(f"{rel}: expected one named Feature")
    scenarios = {}
    for i, line in enumerate(lines):
        if line.lstrip().startswith("@") and (i + 1 == len(lines) or not SCENARIO.match(lines[i + 1])):
            errors.append(f"{rel}:{i + 1} tag must immediately precede a scenario")
        heading = SCENARIO.match(line)
        if not heading:
            continue
        where = f"{rel}:{i + 1}"
        title = line.split(":", 1)[1].strip()
        if not title:
            errors.append(f"{where} needs a scenario title")
        tags = lines[i - 1].split() if i and lines[i - 1].strip().startswith("@") else []
        if len(tags) != 1 or not ID.match(tags[0][1:]):
            errors.append(f"{where} needs exactly one tag above it, its ID (like @PUR-ESC-003)")
            continue
        sid = tags[0][1:]
        j = i - 2
        block = []
        while j >= 0 and lines[j].strip().startswith("#"):
            block.append(lines[j])
            j -= 1
        labels = [m.group(1) for m in map(EVIDENCE.match, block) if m]
        if len(labels) != 1:
            errors.append(f"{where} {sid} needs one '# Evidence [LABEL]:' comment directly above its tag")
        elif not {x.strip() for x in labels[0].split(",")} <= LABELS:
            errors.append(f"{where} {sid} evidence label must be of {', '.join(sorted(LABELS))}")
        body = []
        for j in range(i + 1, len(lines)):
            step = lines[j].strip()
            if step.startswith("@") or SCENARIO.match(step):
                break
            if step and not step.startswith("#"):
                body.append(step)
        steps = check_examples(body, heading.group(1), title, f"{where} {sid}", errors)
        for keyword in ("When", "Then"):
            if not any(s.startswith(keyword + " ") for s in steps):
                errors.append(f"{where} {sid} has no {keyword}")
        if sid in scenarios:
            errors.append(f"{where} {sid} is used twice")
        scenarios[sid] = title
    if not scenarios:
        errors.append(f"{rel} has no scenario")
    return (status.group(1) if status else "?"), scenarios


def read_tests(root, errors):
    """Return ({id: {'full': n, 'partly': n}}, tests, tests citing a spec)."""
    cites, total, citing = {}, 0, 0
    for path in sorted((root / "crates").rglob("*.rs")):
        rel = path.relative_to(root)
        pending, is_test, comment_depth = [], False, 0
        for n, line in enumerate(path.read_text(errors="replace").split("\n"), 1):
            # Rust permits doc comments, including nested block comments, after #[test].
            while is_test and (comment_depth or line.lstrip().startswith("/*")):
                marker = COMMENT_DELIMITER.search(line)
                if marker is None:
                    line = ""
                    break
                comment_depth += 1 if marker[0] == "/*" else -1
                line = line[marker.end():]
            m = CITE.match(line)
            if m:
                if any(sid == m.group(1) for sid, _, _ in pending):
                    errors.append(f"{rel}:{n} repeats a scenario on the same test")
                pending.append((m.group(1), m.group(2), n))
            elif line.strip().startswith("// Spec:"):
                errors.append(f"{rel}:{n} write '// Spec: ID' or '// Spec: ID (partly: what is not asserted)'")
            elif TEST_ATTR.match(line):
                is_test = True
            elif is_test and (not line.strip() or line.lstrip().startswith("//")):
                continue
            elif FN.match(line):
                if pending and not is_test:
                    errors.append(f"{rel}:{pending[0][2]} '// Spec:' must sit above a test")
                if is_test:
                    total += 1
                    citing += bool(pending)
                    for sid, partly, _ in pending:
                        cites.setdefault(sid, {"full": 0, "partly": 0, "at": f"{rel}:{n}"})["partly" if partly else "full"] += 1
                pending, is_test = [], False
            elif (pending or is_test) and not line.lstrip().startswith("#["):
                if pending:
                    errors.append(f"{rel}:{pending[0][2]} '// Spec:' must sit above a test")
                pending, is_test = [], False
        if pending:
            errors.append(f"{rel}:{pending[0][2]} '// Spec:' must sit above a test")
    return cites, total, citing


def check_approved_paths(root, base, errors, amendments=()):
    """A fingerprint in a file cannot detect deleting that file or replacing its status with DRAFT."""
    def git(*args):
        return subprocess.run(["git", "-C", root, *args], capture_output=True, check=True).stdout

    try:
        commit = git("rev-parse", "--verify", "--end-of-options", base + "^{commit}").decode().strip()
        names = git("diff", "--no-ext-diff", "--no-renames", "--name-only", "-z", commit, "--", "specs/")
        for raw in names.split(b"\0"):
            if not raw.endswith(b".feature"):
                continue
            name = raw.decode()
            # Added files have no previous status; only compare paths that existed at the base.
            if not git("ls-tree", "-z", commit, "--", name):
                continue
            old = git("show", f"{commit}:{name}")
            if old.startswith(b"# Status: APPROVED "):
                path = root / name
                if not path.is_file() or not path.read_bytes().startswith(b"# Status: APPROVED "):
                    errors.append(f"{name} was approved at {base} and has been removed or returned to draft")
                else:
                    current = path.read_bytes().replace(b"\r\n", b"\n")
                    if current != old.replace(b"\r\n", b"\n"):
                        digest = hashlib.sha256(current).hexdigest()
                        if f"{name} {digest}" not in amendments:
                            errors.append(f"{name} was approved at {base} and has changed; "
                                          f"owner review required for {name} {digest}")
    except (OSError, UnicodeError, subprocess.CalledProcessError) as e:
        errors.append(f"could not compare approvals against {base}: {e}")


def feature_sources(root, errors):
    """Read the checkout's feature files and verify every ID has a single owner."""
    root = root.resolve()
    sources, owners = {}, {}
    for path in sorted((root / "specs").rglob("*.feature")):
        rel = path.relative_to(root).as_posix()
        if path.resolve() != path.absolute():
            errors.append(f"{rel}: expected a feature file inside this checkout, not a symlink")
            continue
        source = path.read_text(encoding="utf-8")
        sources[rel] = source
        for line in source.splitlines():
            tag = line.strip()
            if tag.startswith("@") and ID.fullmatch(tag[1:]):
                sid = tag[1:]
                if sid in owners:
                    errors.append(f"{rel} {sid} is also in {owners[sid]}")
                else:
                    owners[sid] = rel
    if not sources:
        errors.append("no feature file under specs/")
    return sources, owners


def check(root, verbose=False, out=print, base=None, amendments=()):
    errors = []
    sources, owner = feature_sources(root, errors)
    report = [(rel, *parse_spec(source, rel, errors)) for rel, source in sources.items()]
    cites, total, citing = read_tests(root, errors)
    if base is not None:
        check_approved_paths(root, base, errors, amendments)
    for sid, c in sorted(cites.items()):
        if sid not in owner:
            errors.append(f"{c['at']} cites {sid}, which no spec has")
    sums = [0, 0, 0]
    for rel, status, scenarios in report:
        proven = [s for s in scenarios if cites.get(s, {}).get("full")]
        partly = [s for s in scenarios if s not in proven and cites.get(s, {}).get("partly")]
        unproven = [s for s in scenarios if s not in proven and s not in partly]
        out(f"{rel}  [{status.split(' ')[0]}]  scenarios {len(scenarios)}: full citation {len(proven)}, partial citation {len(partly)}, uncited {len(unproven)}")
        if verbose:
            for s in partly:
                out(f"    partly    {s}  {scenarios[s]}")
            for s in unproven:
                out(f"    uncited   {s}  {scenarios[s]}")
        for k, v in enumerate((proven, partly, unproven)):
            sums[k] += len(v)
    out(f"TOTAL  features {len(report)}: scenarios {sum(sums)}, full citation {sums[0]}, partial citation {sums[1]}, uncited {sums[2]}")
    out(f"tests citing a spec: {citing} of {total}")
    for e in errors:
        out(f"ERROR  {e}")
    out(f"errors: {len(errors)}")
    return len(errors)


def approved_text(text, path, date):
    """Validate and stamp the supplied feature text using the checker's fingerprint."""
    if not STATUS.match(text.split("\n", 1)[0]):
        raise ValueError(f"{path}: no status line")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", date):
        raise ValueError(f"{path}: approval date must be YYYY-MM-DD")
    candidate = f"# Status: APPROVED {date} {fingerprint(date, text)}\n" + text.partition("\n")[2]
    errors = []
    parse_spec(candidate, path, errors)
    if errors:
        raise ValueError("\n".join(errors))
    return candidate


def stamp(path, date):
    """Mark a file approved. Only on the owner's word for this file as it is now."""
    try:
        candidate = approved_text(path.read_text(), path, date)
    except ValueError as exc:
        sys.exit(str(exc))
    path.write_text(candidate)
    print(f"{path}: stamped APPROVED {date}. This is only valid if the owner approved this exact file.")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[2])
    p.add_argument("-v", "--verbose", action="store_true")
    p.add_argument("--base", help="compare approved paths with this Git revision (default: HEAD in the server checkout)")
    p.add_argument("--stamp", type=pathlib.Path, metavar="FILE")
    p.add_argument("--date", default=datetime.date.today().isoformat())
    a = p.parse_args()
    if a.stamp:
        stamp(a.stamp, a.date)
        return 0
    base = a.base or ("HEAD" if (a.root / ".git").exists() else None)
    amendments = os.environ.get("APPROVED_SPEC_REVISIONS", "").splitlines()
    return 1 if check(a.root, a.verbose, base=base, amendments=amendments) else 0


if __name__ == "__main__":
    sys.exit(main())
