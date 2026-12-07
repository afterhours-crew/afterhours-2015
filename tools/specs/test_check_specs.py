# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Tests of check_specs.py: one fixture spec per error (fixtures/<name>/specs),
against the fixture source tree fixtures/source.

    uv run --offline tools/specs/test_check_specs.py
"""
import contextlib
import io
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))
import check_specs  # noqa: E402

FIXTURES = HERE / "fixtures"
SOURCE = FIXTURES / "source"


def codes(name: str) -> list[str]:
    _, errors, _ = check_specs.check(FIXTURES / name, SOURCE)
    return [e.code for e in errors]


class Format(unittest.TestCase):
    def test_the_good_fixture_has_no_error(self):
        features, errors, _ = check_specs.check(FIXTURES / "good", SOURCE)
        self.assertEqual([str(e) for e in errors], [])
        self.assertEqual(len(features), 1)
        self.assertEqual([s.ids[0] for s in features[0].scenarios],
                         ["@DEMO-ADD-001", "@DEMO-ADD-002", "@DEMO-IDLE-001", "@DEMO-ADD-003", "@DEMO-ADD-004"])
        self.assertEqual([s.status for s in features[0].scenarios],
                         ["tested", "@partial", "tested", "@untested", "@not-built"])
        self.assertEqual(features[0].scenarios[1].labels, ["OBSERVED", "INFERRED"])
        self.assertEqual([p.kind for p in features[0].scenarios[0].proofs], ["test", "test", "story"])

    def test_each_error_fixture_gives_exactly_its_error(self):
        for name, code in [
            ("missing-status", "E-STATUS"),
            ("no-id", "E-ID"),
            ("no-evidence", "E-EVIDENCE"),
            ("no-label", "E-LABEL"),
            ("unknown-label", "E-LABEL"),
            ("duplicate-id", "E-DUP"),
            ("missing-test", "E-TEST-MISSING"),
            ("helper-is-not-a-test", "E-TEST-MISSING"),
            ("no-tests-comment", "E-TESTS"),
            ("untested-without-tag", "E-TESTS"),
            ("untested-with-tests", "E-TESTS"),
            ("no-asserts", "E-ASSERTS"),
            ("code-differs-without-line", "E-DIFFERS"),
            ("no-then", "E-STEPS"),
        ]:
            with self.subTest(name):
                self.assertEqual(sorted(set(codes(name))), [code])

    def test_a_malformed_id_is_named_in_the_error(self):
        _, errors, _ = check_specs.check(FIXTURES / "no-id", SOURCE)
        self.assertIn("@add-1", errors[0].text)

    def test_the_duplicate_error_points_at_the_first_use(self):
        _, errors, _ = check_specs.check(FIXTURES / "duplicate-id", SOURCE)
        self.assertEqual(len(errors), 1)
        self.assertIn("specs/demo/adding.feature:9", errors[0].text)
        self.assertEqual(errors[0].path, "specs/demo/idling.feature")


class Source(unittest.TestCase):
    def test_tests_are_found_with_their_module_path(self):
        self.assertEqual(check_specs.rust_tests(SOURCE), {
            "demo::tests::adds_two_numbers",
            "demo::tests::nested::a_brace_in_a_string_does_not_end_the_module",
            "demo::tests::adds_a_negative_number",
            "demo::engine::tests::idles_at_900_rpm",
            "demo::engine::tests::a_test_no_scenario_names",
            "demo::tests::whole::an_integration_test",
        })

    def test_the_report_counts_and_lists_unnamed_tests(self):
        features, _, tests = check_specs.check(FIXTURES / "good", SOURCE)
        text = "\n".join(check_specs.report(features, tests))
        self.assertIn("scenarios 5: tested 2, @partial 1, @untested 1, @not-built 1; @code-differs 1; "
                      "proven by gated tests only 1", text)
        self.assertIn("unnamed: demo::engine::tests::a_test_no_scenario_names", text)
        self.assertIn("unnamed: demo::tests::whole::an_integration_test", text)
        self.assertNotIn("unnamed: demo::tests::adds_two_numbers", text)

    def test_main_exits_1_on_an_error_and_0_without(self):
        for name, code in [("good", 0), ("missing-test", 1)]:
            with contextlib.redirect_stdout(io.StringIO()) as out:
                got = check_specs.main(["--root", str(FIXTURES / name), "--source", str(SOURCE)])
            self.assertEqual(got, code, out.getvalue())


class Guard(unittest.TestCase):
    """--guard in a throwaway git repository (under TMPDIR)."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix="check-specs-"))
        self.addCleanup(shutil.rmtree, self.dir, True)
        shutil.copytree(FIXTURES / "approved" / "specs", self.dir / "specs")
        shutil.copy(FIXTURES / "good" / "specs" / "demo" / "adding.feature", self.dir / "specs" / "demo" / "draft.feature")
        # The draft reuses the approved file's IDs; only the guard is under test.
        self.git("init", "-q")
        self.git("add", "specs")
        self.git("-c", "user.name=test", "-c", "user.email=test@example.invalid", "commit", "-q", "-m", "specs")

    def git(self, *args):
        subprocess.run(["git", "-C", str(self.dir), *args], check=True, capture_output=True)

    def test_an_unchanged_tree_passes(self):
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual((errors, changes), ([], []))

    def test_a_changed_approved_file_is_an_error(self):
        file = self.dir / "specs" / "demo" / "adding.feature"
        file.write_text(file.read_text().replace("the result is 5", "the result is 6"))
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual([(e.code, e.path) for e in errors], [("E-GUARD", "specs/demo/adding.feature")])
        self.assertEqual(changes, ["M\tspecs/demo/adding.feature"])

    def test_a_deleted_or_moved_approved_file_is_an_error(self):
        (self.dir / "specs" / "demo" / "adding.feature").rename(self.dir / "specs" / "demo" / "moved.feature")
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual([e.code for e in errors], ["E-GUARD"])
        self.assertIn("deleted or moved", errors[0].text)
        self.assertEqual(sorted(changes), ["?\tspecs/demo/moved.feature", "D\tspecs/demo/adding.feature"])

    def test_a_changed_draft_and_a_new_file_are_listed_not_errors(self):
        draft = self.dir / "specs" / "demo" / "draft.feature"
        draft.write_text(draft.read_text() + "\n")
        (self.dir / "specs" / "demo" / "new.feature").write_text("# Status: DRAFT (not approved)\n")
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual(errors, [])
        self.assertEqual(sorted(changes), ["?\tspecs/demo/new.feature", "M\tspecs/demo/draft.feature"])

    def test_an_unknown_ref_is_an_error(self):
        errors, _ = check_specs.guard(self.dir, "no-such-ref")
        self.assertEqual([e.code for e in errors], ["E-GUARD"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
