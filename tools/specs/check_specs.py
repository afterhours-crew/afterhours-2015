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
import pathlib
import re
import sys

STATUS = re.compile(r"^# Status: (DRAFT \(not approved\)|APPROVED (\d{4}-\d{2}-\d{2}) ([0-9a-f]{16}))$")
ID = re.compile(r"^[A-Z][A-Z0-9]*(-[A-Z0-9]+)+-\d{3}$")
LABELS = {"TRACED", "OBSERVED", "INFERRED", "CONSTRUCTED"}
EVIDENCE = re.compile(r"^\s*# Evidence \[([A-Z, ]+)\]:")
CITE = re.compile(r"^\s*// Spec: (\S+?)(?: \((partly)(?:: .*)?\))?\s*$")
TEST_ATTR = re.compile(r"^\s*#\[(\w+::)*test\b")
FN = re.compile(r"^\s*(pub(\(\w+\))? )?(async )?fn (\w+)")


def fingerprint(date, text):
    """Fingerprint of the approval date and everything after the status line."""
    body = text.split("\n", 1)[1] if "\n" in text else ""
    return hashlib.sha256((date + "\n" + body).encode()).hexdigest()[:16]


def read_spec(path, rel, errors):
    """Return (status, {id: title}) for one feature file."""
    text = path.read_text()
    lines = text.split("\n")
    status = STATUS.match(lines[0])
    if not status:
        errors.append(f"{rel}:1 first line must be '# Status: DRAFT (not approved)' or '# Status: APPROVED <date> <hash>'")
    elif status.group(2) and status.group(3) != fingerprint(status.group(2), text):
        errors.append(f"{rel} changed after it was approved: ask the owner (do not re-stamp it yourself)")
    scenarios = {}
    for i, line in enumerate(lines):
        if not re.match(r"^\s*Scenario( Outline)?:", line):
            continue
        where = f"{rel}:{i + 1}"
        title = line.split(":", 1)[1].strip()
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
        steps = []
        for step in lines[i + 1:]:
            if not step.strip() or step.strip().startswith(("#", "@", "Scenario")):
                break
            steps.append(step.strip())
        if not any(s.startswith("Then ") for s in steps):
            errors.append(f"{where} {sid} has no Then")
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
        pending, is_test = [], False
        for n, line in enumerate(path.read_text(errors="replace").split("\n"), 1):
            m = CITE.match(line)
            if m:
                pending.append((m.group(1), m.group(2), n))
            elif line.strip().startswith("// Spec:"):
                errors.append(f"{rel}:{n} write '// Spec: ID' or '// Spec: ID (partly: what is not asserted)'")
            elif TEST_ATTR.match(line):
                is_test = True
            elif FN.match(line):
                if pending and not is_test:
                    errors.append(f"{rel}:{pending[0][2]} '// Spec:' must sit above a test")
                if is_test:
                    total += 1
                    citing += bool(pending)
                    for sid, partly, _ in pending:
                        cites.setdefault(sid, {"full": 0, "partly": 0, "at": f"{rel}:{n}"})["partly" if partly else "full"] += 1
                pending, is_test = [], False
    return cites, total, citing


def check(root, verbose=False, out=print):
    errors, owner = [], {}
    specs = root / "specs"
    features = sorted(specs.rglob("*.feature")) if specs.is_dir() else []
    if not features:
        errors.append("no feature file under specs/")
    report = []
    for path in features:
        rel = path.relative_to(root)
        status, scenarios = read_spec(path, rel, errors)
        for sid in scenarios:
            if sid in owner:
                errors.append(f"{rel} {sid} is also in {owner[sid]}")
            owner[sid] = rel
        report.append((rel, status, scenarios))
    cites, total, citing = read_tests(root, errors)
    for sid, c in sorted(cites.items()):
        if sid not in owner:
            errors.append(f"{c['at']} cites {sid}, which no spec has")
    sums = [0, 0, 0]
    for rel, status, scenarios in report:
        proven = [s for s in scenarios if cites.get(s, {}).get("full")]
        partly = [s for s in scenarios if s not in proven and cites.get(s, {}).get("partly")]
        unproven = [s for s in scenarios if s not in proven and s not in partly]
        out(f"{rel}  [{status.split(' ')[0]}]  scenarios {len(scenarios)}: proven {len(proven)}, partly {len(partly)}, unproven {len(unproven)}")
        if verbose:
            for s in partly:
                out(f"    partly    {s}  {scenarios[s]}")
            for s in unproven:
                out(f"    unproven  {s}  {scenarios[s]}")
        for k, v in enumerate((proven, partly, unproven)):
            sums[k] += len(v)
    out(f"TOTAL  features {len(report)}: scenarios {sum(sums)}, proven {sums[0]}, partly {sums[1]}, unproven {sums[2]}")
    out(f"tests citing a spec: {citing} of {total}")
    for e in errors:
        out(f"ERROR  {e}")
    out(f"errors: {len(errors)}")
    return len(errors)


def stamp(path, date):
    """Mark a file approved. Only on the owner's word for this file as it is now."""
    text = path.read_text()
    if not STATUS.match(text.split("\n", 1)[0]):
        sys.exit(f"{path}: no status line")
    path.write_text(f"# Status: APPROVED {date} {fingerprint(date, text)}\n" + text.split("\n", 1)[1])
    print(f"{path}: stamped APPROVED {date}. This is only valid if the owner approved this exact file.")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[2])
    p.add_argument("-v", "--verbose", action="store_true")
    p.add_argument("--stamp", type=pathlib.Path, metavar="FILE")
    p.add_argument("--date", default=datetime.date.today().isoformat())
    a = p.parse_args()
    if a.stamp:
        stamp(a.stamp, a.date)
        return 0
    return 1 if check(a.root, a.verbose) else 0


if __name__ == "__main__":
    sys.exit(main())
