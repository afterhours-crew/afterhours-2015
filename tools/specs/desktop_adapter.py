#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Run the separate graphical launcher's local release regressions for expanded scenarios."""

import base64
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import desktop_webview


# Upstream unit checks remain runnable without the rendered package.
JS = {
    "LCH-MAP-001": [
        ("map", "covers the viewport with the tiles it touches, edge to edge"),
        ("map", "names a tile's file in the set's directory"),
    ],
    "LCH-MAP-002": [("mapfeed", "clears the markers when it lists no world session")],
    "LCH-MAP-003": [
        ("mapfeed", "are you, traffic and rivals, keyed by connection, kind and id"),
        ("mapfeed", "show only the layers switched on, counted per kind"),
        ("map", "places markers in view and leaves out the rest"),
    ],
    "LCH-UPD-003": [("serverpicker", "name the server in use, or nothing for this PC")],
    "LCH-UPD-004": [("carimages", "name the server's file and need no folder here")],
    "LCH-UPD-005": [
        ("serverpicker", "say when a server does not answer, and when it was last seen")
    ],
    "LCH-UPD-008": [
        (
            "updates",
            "never installs from a no-install copy: Auto asks, with the download page",
        ),
        (
            "updates",
            "offers the release page of the new version, and only for a plain version",
        ),
    ],
}
# Use the release's real native test binary when it is built. No installer,
# user profile or OS settings are changed and no game launches.
NATIVE = {
    "LCH-UPD-001": ["a_launcher_elsewhere_uses_the_saved_folder_or_none"],
    "LCH-UPD-002": [
        "a_launcher_in_the_game_folder_uses_it",
        "the_launcher_folder_wins_over_a_different_saved_setting",
    ],
    "LCH-UPD-004": ["a_check_reads_what_the_server_answers"],
    "LCH-UPD-005": ["a_refusal_an_old_server_and_silence_are_told_apart"],
    "LCH-UPD-009": ["a_launcher_elsewhere_uses_the_saved_folder_or_none"],
}
PRESENCE = (
    "a_distinct_package_uses_its_server_even_with_a_legacy_copy_present",
    "local_transitions_never_publish_report_fields_or_guess_gameplay",
)
POLICY = {
    "When the installed desktop launcher in Ask mode considers an update during a background check": (
        "Then the player is offered the update",
        "asks in Ask mode unless dismissed or skipped",
    ),
    "When the installed desktop launcher in Auto mode considers an update while a game session is running": (
        "Then the installation waits",
        "installs in Auto mode only when the gate is open",
    ),
    "When the installed desktop launcher in Off mode considers an update without a manual check": (
        "Then the launcher makes no background check",
        "does nothing in Off mode unless asked",
    ),
}


def run(args, cwd, **options):
    proc = subprocess.run(
        args,
        cwd=cwd,
        text=True,
        errors="replace",
        timeout=180,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        **options,
    )
    if proc.returncode:
        raise ValueError(f"{' '.join(map(str, args))} failed:\n{proc.stdout[-3000:]}")
    return proc.stdout


def bun_env(**extra):
    """Bun prints its per-test "(pass)" lines, which the checks below read, only
    outside an agent session: with CLAUDECODE set it prints the summary alone."""
    env = {key: value for key, value in os.environ.items() if key != "CLAUDECODE"}
    return {**env, **extra}


def javascript(source, module, title):
    path = f"src/lib/state/{module}.test.ts"
    vitest = source / "node_modules/vitest/vitest.mjs"
    if vitest.is_file():
        output = run(
            [
                "node",
                str(vitest),
                "run",
                "--reporter=verbose",
                path,
                "-t",
                re.escape(title),
            ],
            source,
        )
        if title not in output or not re.search(r"\b1 passed\b", output):
            raise ValueError(f"Vitest did not execute {module}: {title}")
        return True
    if not shutil.which("bun"):
        return False
    output = run(
        ["bun", "test", path, "-t", re.escape(title)], source, env=bun_env()
    )
    if not any("(pass)" in line and title in line for line in output.splitlines()):
        raise ValueError(f"Bun did not execute {module}: {title}")
    return True


def native(binary, names, cwd):
    if not binary:
        return False
    executable = str(Path(binary).resolve(strict=True))
    listed = run([executable, "--list", "--format", "terse"], cwd).splitlines()
    for name in names:
        matches = [
            line.removesuffix(": test")
            for line in listed
            if line.endswith(f"::{name}: test")
        ]
        if len(matches) != 1:
            raise ValueError(
                f"Native test {name!r} missing or ambiguous in {executable}"
            )
        output = run([executable, "--exact", matches[0], "--format=pretty"], cwd)
        if f"test {matches[0]} ... ok" not in output:
            raise ValueError(f"Native test {matches[0]} did not pass")
    return True


def check(sid, examples, source, root):
    checks = list(JS.get(sid, ()))
    if sid == "LCH-UPD-007":
        for example in examples:
            if len(example) != 3:
                raise ValueError(f"{sid}: unexpected number of update-preference steps")
            given, when, then = (f"{kind} {step}" for kind, step in example)
            if (
                given
                != "Given a compatible newer launcher is available and the player has not skipped it"
            ):
                raise ValueError(f"Unbound step: {given}")
            if when not in POLICY or POLICY[when][0] != then:
                raise ValueError(f"Unbound update preference: {when}; {then}")
            checks.append(("updates", POLICY[when][1]))
    ran = False
    if checks and source:
        for module, title in checks:
            if javascript(source, module, title):
                print(f"{sid} checked {module}: {title}", file=sys.stderr)
                ran = True
    controller_ran = False
    if (
        source
        and shutil.which("bun")
        and sid
        in {"LCH-UPD-003", "LCH-UPD-004", "LCH-UPD-005", "LCH-UPD-007", "LCH-UPD-008"}
    ):
        controller = Path(__file__).with_name("desktop_controller.test.ts").resolve()
        result = subprocess.run(
            ["bun", "test", str(controller)],
            cwd=source,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=60,
            env=bun_env(
                AFTERHOURS_DESKTOP_SOURCE=str(source),
                AFTERHOURS_DESKTOP_SPEC_ID=sid,
                AFTERHOURS_DESKTOP_CASES=json.dumps(examples),
            ),
        )
        if result.returncode or f"(pass) {sid}" not in result.stdout:
            raise ValueError(
                f"{sid} release controller failed:\\n{result.stdout[-3000:]}"
            )
        print(
            f"{sid} ran the release controller for {len(examples)} example(s)",
            file=sys.stderr,
        )
        ran = True
        controller_ran = True
    native_ran = False
    picture_payload = None
    if source and (
        sid
        in {
            "LCH-UPD-001",
            "LCH-UPD-002",
            "LCH-UPD-004",
            "LCH-UPD-006",
            "LCH-UPD-008",
            "LCH-UPD-009",
            "LCH-UPD-010",
            "LCH-MAP-001",
        }
        or (sid == "FRM-PRES-001" and os.getenv("AFTERHOURS_DISCORD_SOURCE"))
    ):
        manifest = Path(__file__).with_name("desktop_native") / "Cargo.toml"
        target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
        target.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=target, prefix="desktop-spec-") as fixture:
            png = Path(fixture) / "server.png"
            picture = sid in {"LCH-UPD-004", "LCH-MAP-001"}
            if picture:
                png.write_bytes(base64.b64decode(desktop_webview.PNG))
            report = run(
                [
                    "cargo",
                    "run",
                    "--offline",
                    "--locked",
                    "--quiet",
                    "--manifest-path",
                    str(manifest.resolve()),
                    "--",
                    sid,
                ],
                root,
                env={**os.environ, "AFTERHOURS_PROBE_FIXTURE": fixture},
            )
            if picture:
                # The rendered app must receive the bytes returned by desktop content_response.
                result = (Path(fixture) / "response.png").read_bytes()
                if result != png.read_bytes():
                    raise ValueError(
                        f"{sid}: selected server returned a different picture"
                    )
                picture_payload = base64.b64encode(result).decode("ascii")
        native_ran = True
        if f"checked {sid}" not in report:
            raise ValueError(f"{sid}: missing native decision receipt")
        print(
            f"{sid} exercised the release's native code against a recording platform boundary",
            file=sys.stderr,
        )
        ran = True
    rendered = False
    dist = os.getenv("AFTERHOURS_DESKTOP_DIST")
    if (
        source
        and dist
        and sys.platform == "darwin"
        and sid
        in {
            "LCH-UPD-001",
            "LCH-UPD-002",
            "LCH-UPD-003",
            "LCH-UPD-004",
            "LCH-UPD-005",
            "LCH-UPD-006",
            "LCH-UPD-007",
            "LCH-UPD-008",
            "LCH-UPD-009",
            "LCH-UPD-010",
            "LCH-MAP-001",
            "LCH-MAP-002",
            "LCH-MAP-003",
        }
    ):
        host = desktop_webview.host(root)
        desktop_webview.run(
            host, Path(dist).resolve(strict=True), sid, examples, picture_payload
        )
        print(f"{sid} exercised the packaged Svelte screens in WebKit", file=sys.stderr)
        rendered = True
        ran = True
    if sid == "FRM-PRES-001" and native_ran:
        expected = [
            ["Given", "the player has enabled Rich Presence in the desktop launcher"],
            ["When", "the local session reports that the game is running"],
            [
                "Then",
                "the launcher publishes a Playing activity for Afterhours 2015 to its dedicated Discord application",
            ],
            [
                "Then",
                "both packages name the launcher Afterhours2015Launcher.exe so Discord can distinguish it from the unrelated AfterHours game",
            ],
        ]
        if examples != [expected]:
            raise ValueError(f"{sid}: unbound presence or packaging step")
        package = """import {portableLayout} from './scripts/lib/portable.mjs';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const windows = JSON.parse(readFileSync('src-tauri/tauri.windows.conf.json'));
assert.equal(windows.mainBinaryName, 'Afterhours2015Launcher');
assert.deepEqual(windows.bundle.externalBin, ['binaries/Afterhours2015Server']);
const layout = portableLayout({root:process.cwd(),exe:'fixture.exe',pin:{executable_sha256:'1'.repeat(64)}});
assert.deepEqual(layout.slice(0,2).map(file=>file.to), ['Afterhours2015Launcher.exe','Afterhours2015Server.exe']);
"""
        run(
            ["node", "--input-type=module", "-e", package],
            os.environ["AFTERHOURS_DISCORD_SOURCE"],
        )
        print(
            f"{sid} checked the Windows installer and actual portable packaging layout",
            file=sys.stderr,
        )
        return "PASS"
    if sid in NATIVE:
        ran |= native(os.getenv("AFTERHOURS_DESKTOP_NATIVE_TESTS"), NATIVE[sid], root)
    if sid == "FRM-PRES-001":
        ran |= native(os.getenv("AFTERHOURS_DISCORD_NATIVE_TESTS"), PRESENCE, root)
    # For actions also owned by native code, both layers must run.
    if rendered and sid in {"LCH-UPD-003", "LCH-UPD-005", "LCH-MAP-002", "LCH-MAP-003"}:
        return "PASS"
    if rendered and sid == "LCH-UPD-007" and controller_ran:
        return "PASS"
    if rendered and native_ran:
        return "PASS"
    return "PARTIAL" if ran else "NOT RUN"


def main():
    root = Path(sys.argv[1]).resolve(strict=True)
    source = os.environ.get("AFTERHOURS_DESKTOP_SOURCE")
    source = Path(source).resolve(strict=True) if source else None
    results = {}
    for sid, examples in json.load(sys.stdin).items():
        try:
            results[sid] = check(sid, examples, source, root)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            print(f"{sid}: {error}", file=sys.stderr)
            results[sid] = "FAIL"
    print(json.dumps(results))


if __name__ == "__main__":
    main()
