# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Run selected feature steps against the project's optional headless replay fixtures."""
import json
import os
from pathlib import Path
import re
import subprocess

import check_specs


# These cases require the research checkout and the local installation.
# A missing adapter leaves them NOT RUN, including when a release fixture is unavailable.
IDS = frozenset({
    "AMY-RACE-001", "AMY-RACE-002", "PHO-INV-001", "SAV-RST-001",
    "PRO-FLOW-001", "PRO-FLOW-002", "PRO-FLOW-003", "PRO-CAR-002",
    "COL-REC-001", "EVT-REC-001", "GAR-DEST-001", "PRO-SAVE-001", "ITM-CLM-001",
    "EVT-PAY-001", "EVT-NAR-001", "EVT-TOU-001", "EVT-DRG-001", "EVT-DRG-002",
    "FMV-LOC-001", "CRW-01-001", "PUR-OBJ-SOLO-001",
})


def examples(source, sid):
    """Expand a tagged scenario. Reject unsupported setup before running any example."""
    lines = [line.strip() for line in source.splitlines()]
    before_scenarios = True
    start = None
    for i, line in enumerate(lines):
        if line.startswith("@"):
            if (not check_specs.ID.fullmatch(line[1:]) or i + 1 == len(lines)
                    or not check_specs.SCENARIO.match(lines[i + 1])):
                raise ValueError(f"{sid}:{i + 1}: tag must immediately precede a scenario")
            if line == "@" + sid:
                if start is not None:
                    raise ValueError(f"{sid}:{i + 1}: duplicate scenario ID")
                start = i + 1
        elif check_specs.SCENARIO.match(line):
            if not i or not lines[i - 1].startswith("@"):
                raise ValueError(f"{sid}:{i + 1}: scenario needs a tag")
            before_scenarios = False
        elif line.startswith(("Background:", "Rule:", "Example:", "Scenario Template:", "Scenarios:",
                              "Business Need:", "Ability:")):
            raise ValueError(f"{sid}:{i + 1}: unsupported for execution: {line}")
        elif before_scenarios and (line.startswith(("Examples:", "|", '"""', "```"))
                                   or re.match(r"^(Given|When|Then|And|But|\*)(\s|$)", line)):
            raise ValueError(f"{sid}:{i + 1}: instruction outside a scenario: {line}")
    if start is None:
        raise ValueError(f"Unknown scenario {sid}")
    body = []
    for line in lines[start + 1:]:
        if line.startswith("@"):
            break
        if line and not line.startswith("#"):
            body.append(line)
    outline = lines[start].startswith("Scenario Outline:")
    errors = []
    step_lines = check_specs.check_examples(body, outline, lines[start], sid, errors)
    if errors:
        raise ValueError("\n".join(errors))
    steps = []
    kind = None
    for line in step_lines:
        parts = line.split(maxsplit=1)
        if len(parts) != 2 or parts[0] not in ("Given", "When", "Then", "And", "But"):
            raise ValueError(f"{sid}: unsupported step {line}")
        word, text = parts
        if word in ("Given", "When", "Then"):
            kind = word
        elif kind is None:
            raise ValueError(f"{sid}: {word} has no preceding step")
        steps.append([kind, text])
    for required in ("When", "Then"):
        if not any(kind == required for kind, _ in steps):
            raise ValueError(f"{sid}: missing {required}")
    if not outline:
        return [steps]
    cases = []
    columns = None
    for line in body[len(step_lines):]:
        if line.startswith("Examples:"):
            columns = None
            continue
        cells = [re.sub(r"\\([\\|n])", lambda m: "\n" if m[1] == "n" else m[1], cell.strip())
                 for cell in check_specs.TABLE_CELL.findall(line[1:])]
        if columns is None:
            columns = cells
        else:
            values = dict(zip(columns, cells))
            cases.append([[kind, check_specs.PLACEHOLDER.sub(lambda m: values[m[1]], text)]
                          for kind, text in steps])
    return cases


def execute(root, by_file, adapter, supported=IDS):
    cases = {sid: examples((root / path).read_text(encoding="utf-8"), sid)
             for path, ids in by_file.items() for sid in ids if sid in supported}
    if not cases:
        return {}
    if not adapter:
        return dict.fromkeys(cases, "NOT RUN")
    command = [str(Path(adapter).resolve(strict=True)), str(root)]
    proc = subprocess.run(command, input=json.dumps(cases), stdout=subprocess.PIPE,
                          text=True, cwd=root, env=os.environ.copy())
    if proc.returncode:
        return dict.fromkeys(cases, "FAIL")
    result = json.loads(proc.stdout)
    if not isinstance(result, dict) or result.keys() != cases.keys() or any(
        state not in ("PASS", "PARTIAL", "FAIL", "NOT RUN") for state in result.values()
    ):
        raise ValueError("Replay adapter returned an incomplete or invalid scenario result")
    return result
