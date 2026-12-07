#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Exercise the local reviewer's HTTP workflow using disposable spec files."""
import json
import re
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode

import check_specs
import review
import review_sources

HERE = Path(__file__).resolve().parent
CAR = "specs/garage/cars.feature"
GARAGE = "specs/garage/arrive.feature"
OTHER = "specs/police/drive.feature"


class ReviewTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=HERE))) / "repo"
        for number, path in enumerate([CAR, GARAGE, OTHER], start=1):
            feature = self.root / path
            feature.parent.mkdir(parents=True, exist_ok=True)
            feature.write_text(
                f"# Status: DRAFT (not approved)\n\nFeature: Review {number}\n\n"
                "  # Evidence [CONSTRUCTED]: local fixture.\n"
                f"  @TST-REV-{number:03d}\n  Scenario: Open a saved car\n"
                "    When the driver enters the garage\n    Then the saved car is visible\n",
                encoding="utf-8",
            )
        with (self.root / CAR).open("a", encoding="utf-8") as file:
            file.write("\n  # Evidence [OBSERVED]: test receipt.\n  @TST-REV-004\n"
                       "  Scenario: Select a different car\n    When a second car is selected\n"
                       "    Then it is visible\n")
        (self.root / "specs/REGRESSION-BASELINE.md").write_text(
            "Start with [cars](garage/cars.feature).\n"
            "| [Cars again](garage/cars.feature) | [Arrival](garage/arrive.feature) |\n"
        )
        self.start_reviewer()

    def test_dangling_review_link_fails(self):
        (self.root / CAR).unlink()
        with self.assertRaisesRegex(ValueError, "missing feature"):
            review.groups_for(self.root, None)

    def start_reviewer(self, selected=None):
        server = review.make_server(self.root, port=0, selected=selected)
        self.addCleanup(server.server_close)
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.02})
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        self.host, self.port = server.server_address
        self.origin = f"http://{self.host}:{self.port}"
        self.assertEqual(self.host, "127.0.0.1")
        status, catalog = self.request("GET", "/api/specs")
        self.assertEqual(status, 200)
        self.token = catalog["token"]
        self.specs = catalog["specs"]

    def request(self, method, url, *, headers=None, data=None):
        with closing(HTTPConnection(self.host, self.port, timeout=5)) as connection:
            connection.request(method, url, body=data, headers=headers or {})
            response = connection.getresponse()
            return response.status, json.loads(response.read())

    def detail(self, path=CAR):
        status, data = self.request("GET", "/api/spec?" + urlencode({"path": path}))
        self.assertEqual(status, 200, data)
        return data

    def approve(self, detail, **extra_headers):
        headers = {"Content-Type": "application/json", "Origin": self.origin,
                   "X-Review-Token": self.token, **extra_headers}
        data = json.dumps({"path": detail["path"], "revision": detail["revision"]})
        return self.request("POST", "/api/approve", headers=headers, data=data)

    def test_baseline_order_and_group_follow_the_index(self):
        self.assertEqual([(s["path"], s["group"]) for s in self.specs],
                         [(CAR, "baseline"), (GARAGE, "baseline"), (OTHER, "other")])
        first = self.detail()
        self.assertEqual((first["title"], first["status"], first["scenarios"]),
                         ("Review 1", "draft", 2))
        self.assertEqual(first["source"], (self.root / CAR).read_text())

    def test_explicit_queue_preserves_order_and_only_serves_the_selected_files(self):
        omitted = self.detail(CAR)
        file_list = self.root / "specs" / "queue.txt"
        file_list.write_text("# files are relative to this list\n\n"
                             "garage/arrive.feature\npolice/drive.feature\ngarage/arrive.feature\n")
        selected = review.select_files(self.root, [self.root / OTHER], file_list)
        self.start_reviewer(selected)
        self.assertEqual([(s["path"], s["group"], s["scenarios"]) for s in self.specs],
                         [(OTHER, "selected", 1), (GARAGE, "selected", 1)])
        self.assertEqual(self.request("GET", "/api/spec?" + urlencode({"path": CAR}))[0], 404)
        self.assertEqual(self.approve(omitted)[0], 404)
        self.assertEqual((self.root / CAR).read_text(), omitted["source"])
        self.assertEqual(self.approve(self.detail(GARAGE))[0], 200)

    def test_queue_file_fails_clearly_if_empty_or_a_requested_file_is_missing(self):
        file_list = self.root / "queue.txt"
        file_list.write_text("# no specs yet\n\n")
        with self.assertRaises(ValueError):
            review.select_files(self.root, [], file_list)
        file_list.write_text("specs/garage/cars.feature\nspecs/garage/missing.feature\n")
        with self.assertRaisesRegex(ValueError, "missing.feature"):
            review.select_files(self.root, [], file_list)

    def test_approval_preserves_exact_body_and_is_visible_after_reload(self):
        path = self.root / CAR
        content = path.read_text().replace("saved car", "café racer").replace("\n", "\r\n")
        path.write_bytes(content.encode("utf-8"))
        status, approved = self.approve(self.detail())
        self.assertEqual(status, 200, approved)
        self.assertEqual(approved["status"], "approved")
        self.assertEqual(self.detail(), approved)
        self.assertEqual(path.read_bytes().partition(b"\n")[2], content.encode().partition(b"\n")[2])
        self.assertEqual(check_specs.check(self.root, out=lambda _: None), 0)
        self.assertEqual(self.detail(GARAGE)["status"], "draft")
        self.assertEqual(self.approve(approved)[0], 409)

    def source_fixture(self):
        index = self.root / review_sources.INDEX
        index.parent.mkdir()
        index.write_text(
            "| TST-REV-001 | [save](../../crates/save.rs#Account::save) | "
            "[check](../../crates/save.rs#check) | [release]"
            "(https://github.com/afterhours-crew/afterhours-2015/blob/v0.3.0/docs/save.md#L7) |\n"
        )
        code = self.root / "crates/save.rs"
        code.parent.mkdir()
        code.write_text("trait Store {\n    fn save();\n}\nimpl Store for Account {\n"
                        "    fn save() { /* <script> */ }\n}\nfn check() {}\n")
        self.start_reviewer([CAR])
        return code

    def read_page(self, url):
        with closing(HTTPConnection(self.host, self.port, timeout=5)) as connection:
            connection.request("GET", url.split("#")[0])
            response = connection.getresponse()
            return response.status, response.read().decode("utf-8")

    def test_clicking_a_source_opens_the_current_named_function(self):
        self.assertEqual(self.detail()["references"], {})
        code = self.source_fixture()
        refs = self.detail()["references"]["TST-REV-001"]
        self.assertEqual(set(refs), {"implementation", "test", "release"})
        self.assertTrue(refs["release"][0]["url"].endswith("save.md#L7"))
        url = refs["implementation"][0]["url"]
        status, page = self.read_page(url)
        self.assertEqual(status, 200)
        self.assertIn('data-line="5" id="definition"', page)
        self.assertIn("crates/save.rs:5", page)
        self.assertIn("&lt;script&gt;", page)
        self.assertNotIn("<script>", page)
        code.write_text("// New line above both definitions\n" + code.read_text())
        self.assertIn('data-line="6" id="definition"', self.read_page(url)[1])
        code.write_text(code.read_text().replace("impl Store for Account", "impl Store for Other"))
        self.assertEqual(self.read_page(url)[0], 404)
        self.assertEqual(self.read_page(refs["test"][0]["url"])[0], 200)

    def test_only_selected_indexed_rust_sources_can_be_opened(self):
        code = self.source_fixture()
        url = self.detail()["references"]["TST-REV-001"]["implementation"][0]["url"]
        for invalid in [url.replace("TST-REV-001", "TST-REV-002"),
                        url.replace("cars.feature", "arrive.feature"),
                        url.replace("implementation", "release"), url.replace("n=0", "n=99"),
                        url.replace("n=0", "n=-1"), "/source?path=crates/save.rs"]:
            with self.subTest(invalid=invalid):
                self.assertIn(self.read_page(invalid)[0], {400, 404})
        sibling = self.root / "outside-crates.rs"
        code.rename(sibling)
        code.symlink_to(sibling)
        self.assertEqual(self.read_page(url)[0], 404)
        with self.assertRaises(ValueError):
            review_sources.source_page(self.root, "../../outside-crates.rs#check")

    def test_checked_in_scenario_source_links_resolve(self):
        root = review.ROOT
        ids = {tag for path in (root / "specs").rglob("*.feature")
               for tag in re.findall(r"^\s*@([A-Z0-9-]+-\d{3})\s*$", path.read_text(), re.M)}
        index = review_sources.read_index(root)
        self.assertTrue(index, "The project scenario source index is empty")
        targets = set()
        for sid, refs in index.items():
            with self.subTest(scenario=sid):
                self.assertIn(sid, ids)
                for kind in ("implementation", "test"):
                    self.assertTrue(refs[kind])
                    targets.update(target for _, target in refs[kind])
                shown = review_sources.links(index, "feature", "@" + sid)[sid]
                self.assertEqual(len(shown.get("release", [])), len(refs["release"]))
                for _, target in refs["release"]:
                    with self.subTest(release=target):
                        line_range = re.search(r"#L([1-9]\d*)(?:-L([1-9]\d*))?$", target)
                        self.assertIsNotNone(line_range, "Expected positive line numbers")
                        first, last = line_range.groups()
                        self.assertGreaterEqual(int(last or first), int(first))
        for target in sorted(targets):
            with self.subTest(target=target):
                self.assertIn(b'id="definition"', review_sources.source_page(root, target))

    def test_changed_text_requires_a_fresh_read(self):
        detail = self.detail()
        path = self.root / CAR
        changed = detail["source"].replace("visible", "available to drive")
        path.write_text(changed, encoding="utf-8")
        self.assertEqual(self.approve(detail)[0], 409)
        self.assertEqual(path.read_text(), changed)
        self.assertEqual(self.approve(self.detail())[0], 200)

    def test_simultaneous_approvals_accept_one_copy(self):
        detail = self.detail()
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(self.approve, [detail, detail]))
        self.assertEqual(sorted(status for status, _ in results), [200, 409])
        self.assertEqual(check_specs.check(self.root, out=lambda _: None), 0)

    def test_bad_origin_host_and_token_leave_the_draft_untouched(self):
        detail = self.detail()
        for headers in [{"Origin": "http://example.invalid"}, {"Origin": ""},
                        {"Host": "example.invalid"}, {"X-Review-Token": "unknown"}]:
            with self.subTest(headers=headers):
                self.assertEqual(self.approve(detail, **headers)[0], 403)
        self.assertEqual(self.detail(), detail)

    def test_approval_only_targets_regular_feature_files_in_the_catalog(self):
        detail = self.detail()
        path = self.root / CAR
        sibling = self.root / "spare.feature"
        path.rename(sibling)
        path.symlink_to(sibling)
        self.assertEqual(self.approve(detail)[0], 404)
        self.assertEqual(self.approve({**detail, "path": "spare.feature"})[0], 404)
        self.assertEqual(sibling.read_text(), detail["source"])
        status, catalog = self.request("GET", "/api/specs")
        self.assertEqual(status, 200)
        self.assertNotIn(CAR, [s["path"] for s in catalog["specs"]])

    def test_invalid_draft_cannot_be_approved(self):
        path = self.root / CAR
        changed = path.read_text().replace("    Then the saved car is visible\n", "")
        path.write_text(changed, encoding="utf-8")
        detail = self.detail()
        self.assertEqual(detail["status"], "invalid")
        self.assertTrue(detail["errors"])
        self.assertEqual(self.approve(detail)[0], 422)
        self.assertEqual(path.read_text(), changed)


if __name__ == "__main__":
    unittest.main()
