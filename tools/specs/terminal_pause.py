# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Observe the actual automatic terminal bundle in a Unix pseudo-terminal."""
import json
import os
from pathlib import Path
import pty
import select
import shutil
import subprocess
import sys
import tempfile
import time

with tempfile.TemporaryDirectory(prefix="afterhours-bundle-terminal-") as directory:
    root = Path(directory)
    executable = root / "Afterhours"
    shutil.copy2(sys.argv[1], executable)
    main, terminal = pty.openpty()
    try:
        # Keep the bundle's default paths in our fixture.
        env = {**os.environ, "HOME": directory, "XDG_DATA_HOME": directory, "NO_COLOR": "1"}
        with subprocess.Popen([executable], stdin=terminal, stdout=terminal, stderr=terminal,
                              cwd=root, env=env) as process:
            try:
                output = b""
                prompt = b"Press Enter to close this window."
                deadline = time.monotonic() + 30
                while prompt not in output:
                    wait = deadline - time.monotonic()
                    if wait <= 0 or not select.select([main], [], [], wait)[0]:
                        raise RuntimeError(f"No Enter prompt after the launch result: {output[-1800:]!r}")
                    output += os.read(main, 8192)
                before = output.split(prompt, 1)[0].lower()
                try:
                    process.wait(timeout=0.25)
                    waiting = False
                except subprocess.TimeoutExpired:
                    waiting = True
                os.write(main, b"\n")
                print(json.dumps({"outcome_before_prompt": b"error" in before,
                                  "waiting_before_enter": waiting,
                                  "exit_after_enter": process.wait(timeout=10)}))
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
    finally:
        os.close(terminal)
        os.close(main)
