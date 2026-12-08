#!/usr/bin/env -S uv run --offline
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# /// script
# requires-python = ">=3.11"
# ///
"""Execute the Gherkin step tests for the requested specs. Unbound scenarios fail the run."""
import argparse
from collections import Counter
import os
from pathlib import Path
import re
import subprocess
import sys

import check_specs
import review
import replay


def selected_scenarios(root, files, file_list, ids):
    selection = review.select_files(root, files, file_list)
    groups = review.groups_for(root, selection)
    by_file = {}
    seen = set()
    errors = []
    sources, _ = check_specs.feature_sources(root, errors)
    if errors:
        raise ValueError("\n".join(errors))
    for path, group in groups.items():
        source = sources[path]
        if (selection is None and not ids and group != "baseline" and path.startswith("specs/police/")
                and not source.startswith("# Status: APPROVED ")):
            continue
        current_errors = []
        _, scenarios = check_specs.parse_spec(source, path, current_errors)
        if current_errors:
            errors.extend(current_errors)
            continue
        selected = [sid for sid in scenarios if not ids or sid in ids]
        if selected:
            try:
                for sid in selected:
                    replay.examples(source, sid)
            except ValueError as error:
                errors.append(f"{path}: {error}")
            seen.update(selected)
            by_file[path] = selected
    if missing := set(ids) - seen:
        errors.append("Unknown or excluded scenario: " + ", ".join(sorted(missing)))
    if not seen:
        errors.append("No scenarios selected")
    if errors:
        raise ValueError("\n".join(errors))
    return by_file


DESKTOP = {"FRM-PRES-001", *(f"LCH-MAP-{i:03}" for i in range(1, 4)),
           *(f"LCH-UPD-{i:03}" for i in range(1, 11))}
EXTERNAL = replay.IDS | DESKTOP


def declared_bindings(root):
    pattern = re.compile(r"\bfn ((?:executes|partial|also)_\w+)\s*\(")
    return Counter(name for path in (root / "crates").rglob("*.rs")
                   for name in pattern.findall(path.read_text(encoding="utf-8")))


def binding_names(sid):
    suffix = sid.lower().replace("-", "_")
    return [f"{prefix}_{suffix}" for prefix in ("executes", "partial", "also")]


def portable_selection(root, by_file):
    """Normal Rust tests run in public CI. The installation/replay run executes every binding."""
    pattern = re.compile(r"(?m)^[ \t]*#\[ignore\b[^\n]*\]\s*(?:#\[[^\n]*\]\s*|//[^\n]*\n\s*)*(?:async\s+)?fn\s+((?:executes|also)_\w+)\(")
    installed = {name for path in (root / "crates").rglob("*.rs")
                 for name in pattern.findall(path.read_text(encoding="utf-8"))}
    def portable(sid):
        full, _, also = binding_names(sid)
        return sid not in EXTERNAL and not {full, also}.intersection(installed)
    return {path: matched for path, ids in by_file.items() if (matched := [sid for sid in ids if portable(sid)])}


def audit(root, by_file, *, check_index=False):
    declared = declared_bindings(root)
    issues = []
    audit_files = dict(by_file)
    if check_index:
        selected = {sid for ids in by_file.values() for sid in ids}
        groups = review.groups_for(root, None)
        issues.extend(f"{path}: missing from specs/REGRESSION-BASELINE.md"
                      for path in by_file if groups[path] != "baseline")
        missing = EXTERNAL - selected
        # Audit a draft's explicit adapter without promoting it into the settled run.
        for path in sorted(groups.keys() - by_file.keys()):
            if not missing:
                break
            source = (root / path).read_text(encoding="utf-8")
            if source.startswith("# Status: DRAFT (not approved)"):
                _, scenarios = check_specs.parse_spec(source, path, issues)
                bound = sorted(missing.intersection(scenarios))
                for sid in bound:
                    replay.examples(source, sid)
                if bound:
                    audit_files[path] = bound
                    missing = missing.difference(bound)
        issues.extend(f"{sid}: adapter has no scenario in the feature index" for sid in sorted(missing))
    for path, ids in audit_files.items():
        for sid in ids:
            full, partial, companion = binding_names(sid)
            if declared[companion] > 1:
                issues.append(f"{path}: {sid} has duplicate companion tests")
            count = declared[full] + declared[partial] + int(sid in EXTERNAL)
            if count != 1 or partial in declared:
                issues.append(f"{path}: {sid} needs one full executable binding")
    for issue in issues:
        print(issue, file=sys.stderr)
    if not issues:
        print(f"Checked {sum(map(len, audit_files.values()))} scenario bindings in {len(audit_files)} feature files")
    return int(bool(issues))


def execute(root, by_file, cargo_args, replay_adapter=None, desktop_adapter=None, results=None):
    """Report each selected scenario. With `results`, read the libtest output of a run that
    already executed every test (ignored ones included) instead of starting Cargo again."""
    selected = [sid for ids in by_file.values() for sid in ids]
    declared = declared_bindings(root)
    names = {}
    for sid in selected:
        full, partial, companion = binding_names(sid)
        if sid not in EXTERNAL:
            names.update({full: sid, partial: sid})
        if companion in declared:
            names[companion] = sid
    outcomes = {}
    issues = []
    result = subprocess.CompletedProcess([], 0, stdout="")
    if names and results is not None:
        result.stdout = Path(results).read_text(encoding="utf-8", errors="replace")
    elif names:
        cmd = ["cargo", "test", "--offline", "--locked", "--workspace", "--lib", "--tests",
               "--no-fail-fast", *cargo_args, "--", "--include-ignored", "--format=pretty", *names]
        result = subprocess.run(cmd, cwd=root, env={**os.environ, "CARGO_TERM_COLOR": "never"},
                                stdout=subprocess.PIPE, text=True, errors="replace")
    observed = {}
    # installed_fixture::game_dir writes its fingerprint directly to stdout.
    # In serial libtest output it can land between a test name and its result.
    marker = r"installed content: dir=[^\n]+ nfs16_sha256=[0-9a-f]{64} builder_revision=[0-9]+"
    result_line = rf"^test ([\w:]+) \.\.\. (?:\n{marker}\n)?(ok|FAILED|ignored)\b"
    for match in re.finditer(result_line, result.stdout, re.M):
        leaf = match[1].rsplit("::", 1)[-1]
        if leaf not in names:
            # A whole-workspace log holds every test; a filtered Cargo run must match bindings only.
            if results is None:
                issues.append(f"Unexpected test matching a scenario filter: {match[1]}")
            continue
        if leaf in observed:
            issues.append(f"{names[leaf]} has more than one test named {leaf}")
        observed[leaf] = {"ok": "PASS", "FAILED": "FAIL", "ignored": "NOT RUN"}[match[2]]
    if result.returncode:
        for block in re.findall(r"^---- .*? stdout ----\n.*?(?=^---- |^failures:|\Z)", result.stdout, re.M | re.S):
            print(block.rstrip(), file=sys.stderr)
    for ids, adapter in ((replay.IDS, replay_adapter), (DESKTOP, desktop_adapter)):
        outcomes.update(replay.execute(root, by_file, adapter, ids))
    for sid in selected:
        full, partial, companion = binding_names(sid)
        states = [observed[n] for n in (full, partial) if n in observed]
        if len(states) > 1:
            issues.append(f"{sid} has more than one primary test")
        if states:
            outcomes[sid] = "PARTIAL" if partial in observed and states == ["PASS"] else states[0]
        if sid not in outcomes:
            outcomes[sid] = "NOT RUN" if full in declared or partial in declared else "UNBOUND"
        if companion in declared and outcomes[sid] == "PASS":
            outcomes[sid] = observed.get(companion, "NOT RUN")
    counts = {}
    for path, ids in by_file.items():
        print(path)
        for sid in ids:
            state = outcomes[sid]
            counts[state] = counts.get(state, 0) + 1
            print(f"  {state:<8} {sid}")
    for issue in issues:
        print(issue, file=sys.stderr)
    print("  ".join(f"{key} {counts.get(key, 0)}" for key in ["PASS", "FAIL", "PARTIAL", "UNBOUND", "NOT RUN"]))
    return int(bool(result.returncode or issues or counts.get("PASS", 0) != len(selected)))


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, epilog="Arguments after -- are passed to Cargo.")
    parser.add_argument("files", nargs="*", type=Path,
                        help="Feature files. With no selection, run all non-police features plus approved or "
                             "regression-indexed police features.")
    parser.add_argument("--file-list", type=Path, help="One feature path per line, relative to the list")
    parser.add_argument("--id", action="append", default=[], help="Select a scenario ID. Repeat to select several.")
    parser.add_argument("--replay-adapter", default=os.environ.get("AFTERHOURS_SPEC_REPLAY"),
                        help="Local headless story replay adapter executable")
    parser.add_argument("--desktop-adapter", default=os.environ.get("AFTERHOURS_SPEC_DESKTOP"),
                        help="Local desktop release test adapter executable")
    parser.add_argument("--check-bindings", action="store_true", help="Require a complete binding for each selected rule")
    parser.add_argument("--portable", action="store_true", help="Run the Rust scenarios that require no installed fixtures")
    parser.add_argument("--results", type=Path,
                        help="Report from this libtest log of a complete run made with --include-ignored; "
                             "Cargo is not started again")
    parser.add_argument("--without-adapters", action="store_true",
                        help="Report the scenarios bound to Rust tests; count the replay and desktop scenarios as left out")
    split = argv.index("--") if "--" in argv else len(argv)
    args = parser.parse_intermixed_args(argv[:split])
    try:
        by_file = selected_scenarios(review.ROOT, args.files, args.file_list, args.id)
        if args.check_bindings:
            return audit(review.ROOT, by_file, check_index=not (args.files or args.file_list or args.id))
        if args.portable:
            count = sum(map(len, by_file.values()))
            by_file = portable_selection(review.ROOT, by_file)
            if not by_file:
                raise ValueError("No portable scenarios selected")
            print(f"Portable scenario selection: {sum(map(len, by_file.values()))} of {count}")
        if args.without_adapters:
            count = sum(map(len, by_file.values()))
            by_file = {path: kept for path, ids in by_file.items()
                       if (kept := [sid for sid in ids if sid not in EXTERNAL])}
            if not by_file:
                raise ValueError("No Rust scenarios selected")
            kept = sum(map(len, by_file.values()))
            print(f"Rust scenario selection: {kept} of {count}; "
                  f"{count - kept} need the replay or desktop adapter and are left out")
        return execute(review.ROOT, by_file, argv[split + 1:], args.replay_adapter, args.desktop_adapter,
                       args.results)
    except (OSError, ValueError) as error:
        parser.exit(2, f"{error}\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
