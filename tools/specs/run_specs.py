#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Execute the Gherkin step tests for the requested specs. Unbound scenarios fail the run."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

import check_specs
import review


def selected_scenarios(root, files, file_list, ids):
    selection = review.select_files(root, files, file_list)
    groups = review.groups_for(root, selection)
    by_file = {}
    seen = set()
    errors = []
    for path, group in groups.items():
        if selection is None and not ids and group != "baseline":
            continue
        _, scenarios = check_specs.parse_spec((root / path).read_text(encoding="utf-8"), path, errors)
        selected = [sid for sid in scenarios if not ids or sid in ids]
        for sid in selected:
            if sid in seen:
                errors.append(f"{sid} appears in several features")
            seen.add(sid)
        if selected:
            by_file[path] = selected
    if missing := set(ids) - seen:
        errors.append("Unknown or excluded scenario: " + ", ".join(sorted(missing)))
    if not seen:
        errors.append("No scenarios selected")
    if errors:
        raise ValueError("\n".join(errors))
    return by_file


def declared_bindings(root):
    """Distinguish a missing binding from a declared test that did not run here."""
    pattern = re.compile(r"\bfn ((?:executes|partial)_\w+)\s*\(")
    names = set()
    for path in (root / "crates").rglob("*.rs"):
        names.update(pattern.findall(path.read_text(encoding="utf-8")))
    return names


def execute(root, by_file, cargo_args):
    selected = [sid for ids in by_file.values() for sid in ids]
    names = {f"{prefix}_{sid.lower().replace('-', '_')}": sid
             for sid in selected for prefix in ("executes", "partial")}
    cmd = ["cargo", "test", "--offline", "--locked", "--workspace", "--lib", "--tests",
           "--no-fail-fast", *cargo_args, "--", "--include-ignored", "--format=pretty", *names]
    # Cargo runs the regular test binaries with their normal working directory and environment.
    # An ignored test is selected only when its scenario is requested (e.g. installation fixtures).
    result = subprocess.run(cmd, cwd=root, env={**os.environ, "CARGO_TERM_COLOR": "never"},
                            stdout=subprocess.PIPE, text=True, errors="replace")
    outcomes = {}
    issues = []
    for match in re.finditer(r"^test ([\w:]+) \.\.\. (ok|FAILED|ignored)\b", result.stdout, re.M):
        leaf = match[1].rsplit("::", 1)[-1]
        if leaf not in names:
            issues.append(f"Unexpected test matching a scenario filter: {match[1]}")
            continue
        sid = names[leaf]
        if sid in outcomes:
            issues.append(f"{sid} has more than one executable test")
        passed = "PARTIAL" if leaf.startswith("partial_") else "PASS"
        outcomes[sid] = {"ok": passed, "FAILED": "FAIL", "ignored": "NOT RUN"}[match[2]]
    if result.returncode:
        # Keep the assertion message and failing step when Rust reports a failure.
        for block in re.findall(r"^---- .*? stdout ----\n.*?(?=^---- |^failures:|\Z)", result.stdout, re.M | re.S):
            print(block.rstrip(), file=sys.stderr)
    declared = set()
    if len(outcomes) < len(selected):
        declared = {names[name] for name in declared_bindings(root) if name in names}
    counts = {}
    for path, ids in by_file.items():
        print(path)
        for sid in ids:
            state = outcomes.get(sid, "NOT RUN" if sid in declared else "UNBOUND")
            counts[state] = counts.get(state, 0) + 1
            print(f"  {state:<8} {sid}")
    for issue in issues:
        print(issue, file=sys.stderr)
    print("  ".join(f"{key} {counts.get(key, 0)}" for key in ["PASS", "FAIL", "PARTIAL", "UNBOUND", "NOT RUN"]))
    return int(bool(result.returncode or issues or counts.get("PASS", 0) != len(selected)))


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, epilog="Arguments after -- are passed to Cargo.")
    parser.add_argument("files", nargs="*", type=Path, help="Feature files. Defaults to the regression baseline.")
    parser.add_argument("--file-list", type=Path, help="One feature path per line, relative to the list")
    parser.add_argument("--id", action="append", default=[], help="Select a scenario ID. Repeat to select several.")
    split = argv.index("--") if "--" in argv else len(argv)
    args = parser.parse_intermixed_args(argv[:split])
    try:
        by_file = selected_scenarios(review.ROOT, args.files, args.file_list, args.id)
        return execute(review.ROOT, by_file, argv[split + 1:])
    except (OSError, ValueError) as error:
        parser.exit(2, f"{error}\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
