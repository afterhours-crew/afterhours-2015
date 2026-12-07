# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Read the reviewer's scenario-to-source table and display a referenced Rust function."""
from html import escape
import os
from pathlib import Path
import re
from urllib.parse import urlencode


INDEX = Path("specs/evidence/scenario-sources.md")
KINDS = ("implementation", "test", "release")


def read_index(root):
    index = root / INDEX
    if not index.is_file() or index.resolve() != index:
        return {}
    rows = {}
    for line in index.read_text(encoding="utf-8").splitlines():
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) != 4 or not re.fullmatch(r"[A-Z0-9-]+-\d{3}", cells[0]):
            continue
        rows[cells[0]] = {kind: re.findall(r"\[([^\]]+)\]\(([^)]+)\)", cell)
                          for kind, cell in zip(KINDS, cells[1:])}
    return rows


def links(index, feature, source):
    result = {}
    for sid in re.findall(r"^\s*@([A-Z0-9-]+-\d{3})\s*$", source, re.M):
        if sid not in index:
            continue
        groups = {}
        for kind, entries in index[sid].items():
            items = []
            for n, (label, target) in enumerate(entries):
                if kind == "release":
                    if not target.lower().startswith("https://github.com/afterhours-crew/afterhours-2015/blob/"):
                        continue
                    url = target
                else:
                    url = "/source?" + urlencode(dict(feature=feature, sid=sid, kind=kind, n=n)) + "#definition"
                items.append(dict(label=label, url=url))
            if items:
                groups[kind] = items
        result[sid] = groups
    return result


def definition_line(lines, symbol):
    parts = symbol.split("::")
    if len(parts) > 2 or not all(re.fullmatch(r"[A-Za-z_]\w*", part) for part in parts):
        raise ValueError("Invalid Rust function name")
    function = re.compile(r"^\s*(?:(?:pub(?:\([^)]*\))?|async|unsafe|const|default)\s+)*fn\s+" +
                          re.escape(parts[-1]) + r"\b")
    matches = []
    owner = ""
    for n, line in enumerate(lines, start=1):
        # The qualified form disambiguates a trait declaration and its named impl.
        if line.startswith("impl "):
            owner = line
        elif line.startswith("}"):
            owner = ""
        if function.match(line) and (len(parts) == 1 or re.search(r"\b" + parts[0] + r"\b", owner)):
            matches.append(n)
    if len(matches) != 1:
        raise ValueError(f"Expected one definition for {symbol}, found {len(matches)}")
    return matches[0]


def source_page(root, target):
    filename, separator, symbol = target.partition("#")
    path = Path(os.path.abspath(root / INDEX.parent / filename))
    if (not separator or path.suffix != ".rs" or not path.is_relative_to(root / "crates")
            or path.resolve() != path or not path.is_file()):
        raise ValueError("The indexed Rust source is unavailable")
    lines = path.read_text(encoding="utf-8").splitlines()
    n = definition_line(lines, symbol)
    numbered = []
    for pos, line in enumerate(lines, start=1):
        marker = ' id="definition"' if pos == n else ""
        numbered.append(f'<span class="source-line" data-line="{pos}"{marker}>{escape(line)}</span>')
    title = escape(f"{path.relative_to(root)}:{n} — {symbol}")
    return (f'<!doctype html><html lang="en"><meta charset="utf-8"><title>{title}</title>'
            f'<link rel="stylesheet" href="/style.css"><body class="code-page"><h1>{title}</h1>'
            f'<pre>{"".join(numbered)}</pre></body></html>').encode("utf-8")
