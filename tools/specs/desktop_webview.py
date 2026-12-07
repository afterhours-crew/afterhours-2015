# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Serve only the local dist directory and run a Gherkin example in the native WebKit host."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import threading


class Assets(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def host(root):
    override = os.getenv("AFTERHOURS_DESKTOP_WEBVIEW")
    if override:
        return str(Path(override).resolve(strict=True))
    build = (
        Path(os.environ.get("CARGO_TARGET_DIR", root / "target")) / "desktop-webview"
    )
    build.mkdir(parents=True, exist_ok=True)
    source = Path(__file__).with_suffix(".swift")
    binary = build / "spec-host"
    if not binary.exists() or binary.stat().st_mtime < source.stat().st_mtime:
        subprocess.run(
            [
                "swiftc",
                "-module-cache-path",
                str(build / "swift-modules"),
                str(source),
                "-o",
                str(binary),
            ],
            check=True,
        )
    return str(binary)


# A one-pixel, opaque violet PNG used by the selected fixture server.
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGOIFjz9HwAEOQI3I/OPGQAAAABJRU5ErkJggg=="


def run(host, dist, sid, examples, picture):
    script = Path(__file__).with_suffix(".js")
    fixture = {"png": picture or PNG}
    if sid == "LCH-UPD-004":
        sample = (
            Path(os.environ["AFTERHOURS_DESKTOP_SOURCE"]) / "src/lib/state/sample.ts"
        )
        # This is data for the native API boundary. The release frontend runs in desktop mode.
        command = [
            "bun",
            "-e",
            "console.log(JSON.stringify((await import(process.argv[1])).SAMPLE_PROFILE))",
            str(sample),
        ]
        fixture["profile"] = json.loads(subprocess.check_output(command, text=True))
    with ThreadingHTTPServer(
        ("127.0.0.1", 0), partial(Assets, directory=dist)
    ) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for steps in examples:
                args = [host, f"http://127.0.0.1:{server.server_port}/", str(script)]
                result = subprocess.run(
                    args,
                    input=json.dumps({"id": sid, "steps": steps, **fixture}),
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
                if result.returncode or result.stdout.strip() != "PASS":
                    raise ValueError(
                        f"{sid} WebKit: {result.stdout} {result.stderr[-700:]}"
                    )
        finally:
            server.shutdown()
            thread.join()
