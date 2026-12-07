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
import os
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
# Throwaway files stay inside the repository (never the system temp
# directory): tools/specs/.tmp, removed again after each test.
SCRATCH = HERE / ".tmp"

GOOD = '''# Status: DRAFT (not approved)

Feature: Demo

  # Evidence [TRACED]: client 0x140000000 adds its two arguments.
  # Tests:
  #   - demo::tests::adds_two_numbers
  #       asserts 2 + 3 = 5.
  @DEMO-ADD-001
  Scenario: Two numbers are added
    When 2 and 3 are added
    Then the result is 5
'''


def inline(text: str) -> list[str]:
    """The error codes of one feature file given as text."""
    _, errors = check_specs.parse_feature("specs/demo/inline.feature", text)
    return sorted({e.code for e in errors})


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

    def test_the_inline_feature_is_good(self):
        self.assertEqual(inline(GOOD), [])

    def test_an_unknown_tag_is_an_error_not_a_tested_scenario(self):
        self.assertEqual(inline(GOOD.replace("@DEMO-ADD-001", "@DEMO-ADD-001 @partail")), ["E-TAG"])

    def test_a_label_with_no_evidence_text_is_an_error(self):
        self.assertEqual(inline(GOOD.replace(": client 0x140000000 adds its two arguments.", ":")), ["E-EVIDENCE"])

    def test_story_cases_alone_do_not_make_a_scenario_tested(self):
        story = GOOD.replace("demo::tests::adds_two_numbers", "story: no-such-case / no row")
        self.assertEqual(inline(story), ["E-TESTS"])
        self.assertEqual(inline(story.replace("@DEMO-ADD-001", "@DEMO-ADD-001 @partial")), [])

    def test_gated_tests_alone_need_the_gated_tag_and_only_they_take_it(self):
        gated = GOOD.replace("adds_two_numbers", "adds_two_numbers [gated: DEMO_DIR]")
        self.assertEqual(inline(gated), ["E-GATED"])
        self.assertEqual(inline(gated.replace("@DEMO-ADD-001", "@DEMO-ADD-001 @gated")), [])
        self.assertEqual(inline(GOOD.replace("@DEMO-ADD-001", "@DEMO-ADD-001 @gated")), ["E-GATED"])

    def test_a_tree_without_a_feature_and_a_stray_file_are_errors(self):
        root = scratch_dir(self)
        (root / "specs" / "demo").mkdir(parents=True)
        _, errors, _ = check_specs.check(root, SOURCE)
        self.assertEqual([e.code for e in errors], ["E-NONE"])
        (root / "specs" / "demo" / "adding.feature").write_text(GOOD)
        (root / "specs" / "demo" / "adding.feature.txt").write_text(GOOD)
        (root / "specs" / "README.md").write_text("**Status: DRAFT (not approved)**\n")
        _, errors, _ = check_specs.check(root, SOURCE)
        self.assertEqual([(e.code, e.path) for e in errors], [("E-FILE", "specs/demo/adding.feature.txt")])
        (root / "specs" / "README.md").write_text("# Guide\n")
        _, errors, _ = check_specs.check(root, SOURCE)
        self.assertEqual(sorted(e.code for e in errors), ["E-FILE", "E-STATUS"])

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
        self.assertIn("scenarios 5: tested 1, @partial 1, @untested 1, @not-built 1; @code-differs 1; "
                      "@gated (proven by gated tests only) 1", text)
        self.assertIn("unnamed: demo::engine::tests::a_test_no_scenario_names", text)
        self.assertIn("unnamed: demo::tests::whole::an_integration_test", text)
        self.assertNotIn("unnamed: demo::tests::adds_two_numbers", text)

    def test_main_exits_1_on_an_error_and_0_without(self):
        for name, code in [("good", 0), ("missing-test", 1)]:
            with contextlib.redirect_stdout(io.StringIO()) as out:
                got = check_specs.main(["--root", str(FIXTURES / name), "--source", str(SOURCE)])
            self.assertEqual(got, code, out.getvalue())


def scratch_dir(case: unittest.TestCase) -> Path:
    SCRATCH.mkdir(exist_ok=True)
    path = Path(tempfile.mkdtemp(prefix="check-specs-", dir=SCRATCH))

    def clean():
        shutil.rmtree(path, True)
        with contextlib.suppress(OSError):
            os.rmdir(SCRATCH)
    case.addCleanup(clean)
    return path


class Guard(unittest.TestCase):
    """The guard in a throwaway git repository under tools/specs/.tmp."""

    def setUp(self):
        self.dir = scratch_dir(self)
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
        # Two errors: the approved file is gone, and the file at the new path
        # says APPROVED without being approved at the ref.
        self.assertEqual(sorted((e.code, e.path) for e in errors),
                         [("E-GUARD", "specs/demo/adding.feature"), ("E-GUARD", "specs/demo/moved.feature")])
        self.assertIn("deleted or moved", errors[0].text)
        self.assertEqual(sorted(changes), ["?\tspecs/demo/moved.feature", "D\tspecs/demo/adding.feature"])

    def test_a_changed_draft_and_a_new_file_are_listed_not_errors(self):
        draft = self.dir / "specs" / "demo" / "draft.feature"
        draft.write_text(draft.read_text() + "\n")
        (self.dir / "specs" / "demo" / "new.feature").write_text("# Status: DRAFT (not approved)\n")
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual(errors, [])
        self.assertEqual(sorted(changes), ["?\tspecs/demo/new.feature", "M\tspecs/demo/draft.feature"])

    def test_a_draft_stamped_approved_is_an_error(self):
        draft = self.dir / "specs" / "demo" / "draft.feature"
        text = draft.read_text()
        self.assertTrue(text.startswith("# Status: DRAFT (not approved)\n"))
        draft.write_text(text.replace("# Status: DRAFT (not approved)", "# Status: APPROVED 2026-12-07", 1))
        errors, changes = check_specs.guard(self.dir, "HEAD")
        self.assertEqual([(e.code, e.path) for e in errors], [("E-GUARD", "specs/demo/draft.feature")])
        self.assertIn("not APPROVED at HEAD", errors[0].text)
        self.assertEqual(changes, ["M\tspecs/demo/draft.feature"])

    def test_a_new_file_already_stamped_approved_is_an_error(self):
        (self.dir / "specs" / "demo" / "new.feature").write_text("# Status: APPROVED 2026-12-07\n")
        (self.dir / "specs" / "NEW.md").write_text("**Status: APPROVED 2026-12-07**\n")
        errors, _ = check_specs.guard(self.dir, "HEAD")
        self.assertEqual(sorted((e.code, e.path) for e in errors),
                         [("E-GUARD", "specs/NEW.md"), ("E-GUARD", "specs/demo/new.feature")])

    def test_main_guards_without_being_asked_and_refuses_approved_files_it_cannot_compare(self):
        # The throwaway repository has no origin/main: its APPROVED file cannot be verified.
        with contextlib.redirect_stdout(io.StringIO()) as out:
            got = check_specs.main(["--root", str(self.dir), "--source", str(SOURCE)])
        self.assertEqual(got, 1)
        self.assertIn("E-GUARD specs/demo/adding.feature", out.getvalue())
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        file = self.dir / "specs" / "demo" / "adding.feature"
        file.write_text(file.read_text().replace("the result is 5", "the result is 6"))
        self.git("-c", "user.name=test", "-c", "user.email=test@example.invalid", "commit", "-q", "-am", "edit")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            got = check_specs.main(["--root", str(self.dir), "--source", str(SOURCE), "--guard", "HEAD"])
        self.assertEqual(got, 1)
        # --guard HEAD sees no change; the default branch is compared all the same.
        self.assertIn("at origin/main, changed since", out.getvalue())
        self.assertNotIn("at HEAD, changed since", out.getvalue())

    def test_an_unknown_ref_is_an_error(self):
        errors, _ = check_specs.guard(self.dir, "no-such-ref")
        self.assertEqual([e.code for e in errors], ["E-GUARD"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
