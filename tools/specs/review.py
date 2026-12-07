#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Read and approve local feature files in a browser."""

import argparse
import datetime
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import secrets
import stat
import tempfile
import threading
from urllib.parse import parse_qs, urlsplit

import check_specs
import review_sources


ROOT = Path(__file__).resolve().parents[2]
ASSETS = Path(__file__).with_name("reviewer")
STATIC = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/app.js": ("app.js", "text/javascript; charset=utf-8"),
    "/style.css": ("style.css", "text/css; charset=utf-8"),
}


def feature_path(root, file):
    """Return a real feature in this checkout, excluding symbolic links."""
    path = Path(os.path.abspath(file))
    if (path.suffix != ".feature" or not path.is_relative_to(root / "specs")
            or path.resolve() != path or not path.is_file()):
        raise ValueError(f"Expected a feature file inside {root / 'specs'}: {file}")
    return path


def select_files(root, files, file_list=None):
    """Combine command-line files and a UTF-8 list into an ordered selection."""
    files = list(map(Path, files))
    if file_list is not None:
        file_list = Path(file_list)
        for line in file_list.read_text(encoding="utf-8-sig").splitlines():
            entry = line.strip()
            if entry and not entry.startswith("#"):
                files.append(file_list.parent / entry)
        if not files:
            raise ValueError(f"No feature files listed in {file_list}")
    if not files:
        return None
    root = Path(root).resolve()
    return list(dict.fromkeys(feature_path(root, file).relative_to(root).as_posix() for file in files))


def groups_for(root, selected):
    if selected is not None:
        return {feature_path(root, root / name).relative_to(root).as_posix(): "selected"
                for name in selected}
    specs = root / "specs"
    index = (specs / "REGRESSION-BASELINE.md").read_text(encoding="utf-8")
    files = {path.relative_to(root).as_posix() for path in specs.rglob("*.feature")
             if path.is_file() and path.resolve() == path}
    groups = {}
    for href in re.findall(r"\]\(([^)#]+\.feature)\)", index):
        name = f"specs/{href}"
        if name not in files:
            raise ValueError(f"Regression review links to a missing feature: {name}")
        groups[name] = "baseline"
    groups.update((name, "other") for name in sorted(files - groups.keys()))
    return groups


def describe(raw, name, group):
    errors = []
    try:
        source = raw.decode("utf-8")
    except UnicodeDecodeError:
        source = raw.decode("utf-8", errors="replace")
        errors.append("The feature file must use UTF-8 text.")
    # Match the universal newlines used by check_specs when reading a file.
    normalized = source.replace("\r\n", "\n").replace("\r", "\n")
    header, scenarios = check_specs.parse_spec(normalized, name, errors)
    heading = re.search(r"^\s*Feature:[ \t]*(.+)$", normalized, re.MULTILINE)
    status = "approved" if header.startswith("APPROVED ") else "draft"
    return {
        "path": name,
        "area": Path(name).parent.name,
        "group": group,
        "title": heading.group(1).strip() if heading else Path(name).stem,
        "status": "invalid" if errors else status,
        "scenarios": len(scenarios),
        "source": source,
        "revision": hashlib.sha256(raw).hexdigest(),
        "errors": errors,
    }


class Problem(Exception):
    def __init__(self, status, message):
        super().__init__(message)
        self.status = status


class Reviewer(ThreadingHTTPServer):
    def __init__(self, root, port, selected):
        self.root = Path(root).resolve()
        self.groups = groups_for(self.root, selected)
        self.sources = review_sources.read_index(self.root)
        self.token = secrets.token_urlsafe(32)
        self.approval_lock = threading.Lock()
        super().__init__(("127.0.0.1", port), Handler)
        self.host = "127.0.0.1" if self.server_port == 80 else f"127.0.0.1:{self.server_port}"
        self.origin = f"http://{self.host}"

    def path_for(self, name):
        if not isinstance(name, str) or name not in self.groups:
            raise Problem(404, "This file is outside the review list.")
        try:
            return feature_path(self.root, self.root / name)
        except ValueError:
            raise Problem(404, "This feature file is no longer available.") from None

    def detail(self, name, *, references=True):
        path = self.path_for(name)
        info = describe(path.read_bytes(), name, self.groups[name])
        if references:
            info["references"] = review_sources.links(self.sources, name, info["source"])
        return info

    def source(self, query):
        params = parse_qs(query)
        if set(params) != {"feature", "sid", "kind", "n"} or any(len(vals) != 1 for vals in params.values()):
            raise Problem(400, "A single indexed source is required.")
        name, sid, kind, n = (params[k][0] for k in ("feature", "sid", "kind", "n"))
        feature = self.path_for(name).read_text(encoding="utf-8")
        if (kind not in ("implementation", "test") or not re.fullmatch(r"[0-9]{1,3}", n)
                or ("@" + sid) not in [line.strip() for line in feature.splitlines()]):
            raise Problem(404, "This source is outside the selected scenario.")
        try:
            _, target = self.sources[sid][kind][int(n)]
            return review_sources.source_page(self.root, target)
        except (KeyError, IndexError, ValueError, OSError):
            raise Problem(404, "The referenced file or function is unavailable.") from None

    def approve(self, name, revision):
        with self.approval_lock:
            path = self.path_for(name)
            raw = path.read_bytes()
            info = describe(raw, name, self.groups[name])
            if revision != info["revision"]:
                raise Problem(409, "This file changed. Reload and read the current version before approving.")
            if info["status"] == "approved":
                raise Problem(409, "This version is already approved.")
            if info["errors"]:
                raise Problem(422, "\n".join(info["errors"]))

            source = info["source"].replace("\r\n", "\n").replace("\r", "\n")
            stamp = check_specs.approved_text(source, path, datetime.date.today().isoformat())
            # Replace only the header, retaining the reviewed bytes and their original newlines.
            approved = stamp.split("\n", 1)[0].encode() + raw[len(raw.splitlines()[0]):]
            with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".review-", delete=False) as tmp:
                temp = Path(tmp.name)
            try:
                temp.write_bytes(approved)
                temp.chmod(stat.S_IMODE(path.stat().st_mode))
                if self.path_for(name).read_bytes() != raw:
                    raise Problem(409, "This file changed while approving. Reload to review it again.")
                os.replace(temp, path)
            finally:
                temp.unlink(missing_ok=True)
            info = describe(approved, name, self.groups[name])
            info["references"] = review_sources.links(self.sources, name, info["source"])
            return info


class Handler(BaseHTTPRequestHandler):
    def send_body(self, status, data, mime="application/json; charset=utf-8"):
        if not isinstance(data, bytes):
            data = json.dumps(data).encode()
        self.send_response(status)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy",
                         "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    def verify_origin(self, write):
        if self.headers.get_all("Host") != [self.server.host]:
            raise Problem(403, "Use the local reviewer address.")
        if not write and not self.path.startswith("/api/"):
            return  # The owner can follow a link to the page from another tab.
        origins = self.headers.get_all("Origin", [])
        if (origins or write) and origins != [self.server.origin]:
            raise Problem(403, "Open the reviewer on its local address.")
        if self.headers.get("Sec-Fetch-Site") == "cross-site":
            raise Problem(403, "Cross-site requests are refused.")

    def do_GET(self):
        try:
            self.verify_origin(False)
            route = urlsplit(self.path)
            if route.path in STATIC:
                file, mime = STATIC[route.path]
                self.send_body(200, (ASSETS / file).read_bytes(), mime)
            elif route.path == "/source":
                self.send_body(200, self.server.source(route.query), "text/html; charset=utf-8")
            elif route.path == "/api/specs":
                specs = []
                for name in self.server.groups:
                    try:
                        info = self.server.detail(name, references=False)
                    except (Problem, FileNotFoundError):
                        continue
                    specs.append({k: v for k, v in info.items() if k not in ("source", "revision", "errors")})
                self.send_body(200, {"token": self.server.token, "specs": specs})
            elif route.path == "/api/spec":
                names = parse_qs(route.query).get("path", [])
                if len(names) != 1:
                    raise Problem(400, "A single feature path is required.")
                self.send_body(200, self.server.detail(names[0]))
            else:
                raise Problem(404, "Unknown reviewer page.")
        except Problem as e:
            self.send_body(e.status, {"error": str(e)})
        except FileNotFoundError:
            self.send_body(404, {"error": "The requested file is unavailable."})
        except ValueError:
            self.send_body(400, {"error": "Invalid reviewer URL."})
        except OSError:
            self.send_body(500, {"error": "Could not read the requested file."})

    do_HEAD = do_GET

    def do_POST(self):
        try:
            self.verify_origin(True)
            if self.path != "/api/approve":
                raise Problem(404, "Unknown reviewer action.")
            token = self.headers.get("X-Review-Token", "")
            if not token.isascii() or not secrets.compare_digest(token, self.server.token):
                raise Problem(403, "Refresh the reviewer to approve a file.")
            if self.headers.get_content_type() != "application/json":
                raise Problem(415, "Approval requires a JSON request.")
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 8192:
                raise Problem(400, "Invalid approval request size.")
            fields = json.loads(self.rfile.read(length))
            if not isinstance(fields, dict) or not all(isinstance(fields.get(k), str) for k in ("path", "revision")):
                raise Problem(400, "The file path and reviewed revision are required.")
            result = self.server.approve(fields["path"], fields["revision"])
            self.send_body(200, result)
        except Problem as e:
            self.send_body(e.status, {"error": str(e)})
        except ValueError:
            self.send_body(400, {"error": "Invalid approval request."})
        except OSError:
            self.send_body(500, {"error": "Could not save the approval. Refresh before trying again."})


def make_server(root, port=0, selected=None):
    return Reviewer(root, port, selected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8765, help="Local port (default 8765, 0 selects a free port)")
    parser.add_argument("--file-list", type=Path, help="UTF-8 file of feature paths relative to its directory")
    parser.add_argument("files", nargs="*", type=Path, help="Feature paths in review order")
    args = parser.parse_intermixed_args()
    if not 0 <= args.port <= 65535:
        parser.error("--port must be between 0 and 65535")
    try:
        selected = select_files(ROOT, args.files, args.file_list)
        server = make_server(ROOT, args.port, selected)
    except (OSError, ValueError) as e:
        parser.exit(1, f"{e}\n")
    with server:
        print(f"Spec reviewer: {server.origin}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
