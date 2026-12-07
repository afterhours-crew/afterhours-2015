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
    "EVT-PAY-001", "EVT-NAR-001", "EVT-TOU-001", "EVT-DRG-001",
    "FMV-LOC-001", "CRW-01-001",
})


def examples(source, sid):
    """Expand the selected, structurally validated scenario, preserving its step order."""
    lines = iter(line.strip() for line in source.splitlines())
    for line in lines:
        if line == "@" + sid:
            break
    else:
        raise ValueError(f"Unknown scenario {sid}")
    title = next(lines)
    steps, rows = [], []
    columns = None
    kind = None
    for line in lines:
        if line.startswith("@"):
            break
        if not line or line.startswith("#"):
            continue
        if line.startswith("Examples:"):
            columns = []
        elif columns is not None:
            cells = [re.sub(r"\\([\\|n])", lambda m: "\n" if m[1] == "n" else m[1], cell.strip())
                     for cell in check_specs.TABLE_CELL.findall(line[1:])]
            if not columns:
                columns = cells
            else:
                if len(columns) != len(cells):
                    raise ValueError(f"{sid}: incorrect Examples row width")
                rows.append(dict(zip(columns, cells)))
        else:
            word, text = line.split(maxsplit=1)
            if word in ("Given", "When", "Then"):
                kind = word
            elif word not in ("And", "But") or kind is None:
                raise ValueError(f"{sid}: unsupported step {line}")
            steps.append((kind, text))
    if title.startswith("Scenario Outline:") and not rows:
        raise ValueError(f"{sid}: no Examples")
    return [[[kind, check_specs.PLACEHOLDER.sub(lambda m: values[m[1]], text)]
             for kind, text in steps] for values in rows or [{}]]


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
