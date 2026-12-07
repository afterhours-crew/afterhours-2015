#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Tests of check_specs.py: uv run --offline tools/specs/test_check_specs.py"""
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import check_specs  # noqa: E402

SPEC = """# Status: DRAFT (not approved)

Feature: Adding

  # Evidence [TRACED]: client 0x1.
  @ADD-ONE-001
  Scenario: One and one
    Given 1
    When 1 is added
    Then the sum is 2

  # Evidence [OBSERVED, INFERRED]: capture row 7.
  @ADD-ONE-002
  Scenario: Two and two
    When 2 is added to 2
    Then the sum is 4

  # Evidence [TRACED]: client 0x2.
  @ADD-ONE-003
  Scenario: Nothing
    When nothing is added
    Then the sum is 0
"""
TESTS = """
// Spec: ADD-ONE-001
#[test]
fn adds_one() {}

// Spec: ADD-ONE-002 (partly: only the sign is asserted)
#[tokio::test]
async fn adds_two() {}

#[test]
fn cites_nothing() {}
"""

OUTLINE = """  # Evidence [OBSERVED]: capture row 9.
  @ADD-ONE-004
  Scenario Outline: Adding <input> in <case name>
    When the input is <input>
    Then the sum is <sum>

    Examples:
      | case name | input | sum |
      | one       | 1     | 1   |
"""


class Case(unittest.TestCase):
    def run_check(self, spec=SPEC, tests=TESTS, extra=None):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            root = pathlib.Path(d)
            (root / "specs/demo").mkdir(parents=True)
            (root / "crates/demo/src").mkdir(parents=True)
            (root / "specs/demo/adding.feature").write_text(spec)
            (root / "crates/demo/src/lib.rs").write_text(tests)
            for name, text in (extra or {}).items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text)
            lines = []
            n = check_specs.check(root, verbose=True, out=lines.append)
            return n, "\n".join(lines)

    def bad(self, needle, **kw):
        n, out = self.run_check(**kw)
        self.assertGreater(n, 0, out)
        self.assertIn(needle, out)

    def test_good_tree_passes_and_counts(self):
        n, out = self.run_check()
        self.assertEqual(n, 0, out)
        self.assertIn("scenarios 3: full citation 1, partial citation 1, uncited 1", out)
        self.assertIn("uncited   ADD-ONE-003", out)
        self.assertIn("tests citing a spec: 2 of 3", out)

    def test_status_line_is_required(self):
        self.bad("first line must be", spec=SPEC.replace("# Status: DRAFT (not approved)", "# Status: draft"))

    def test_scenario_needs_an_id(self):
        self.bad("needs exactly one tag", spec=SPEC.replace("  @ADD-ONE-001\n", ""))

    def test_no_second_tag(self):
        self.bad("needs exactly one tag", spec=SPEC.replace("@ADD-ONE-001", "@ADD-ONE-001 @partial"))

    def test_tag_requires_a_scenario_on_the_next_line(self):
        self.bad("must immediately precede a scenario", spec=SPEC + "\n  @ADD-ONE-004\n")
        self.bad("must immediately precede a scenario",
                 spec=SPEC.replace("Scenario: Nothing", "Scenaro: Nothing"))

    def test_outline_with_named_columns_comments_and_multiple_examples(self):
        another = r"""
    Examples: More inputs
      # The case label includes a literal pipe.
      | sum | input | case name   |
      | 2   | 2     | two \| two  |
"""
        n, out = self.run_check(spec=SPEC + OUTLINE + another)
        self.assertEqual(n, 0, out)

    def test_outline_requires_a_header_and_at_least_one_row_for_each_examples_block(self):
        no_examples = OUTLINE.split("    Examples:")[0]
        self.bad("needs Examples:", spec=SPEC + no_examples)
        self.bad("needs a header and at least one row", spec=SPEC + OUTLINE + "\n    Examples:\n")
        self.bad("needs a header and at least one row", spec=SPEC + OUTLINE.rsplit("      | one", 1)[0])

    def test_example_cells_and_column_names(self):
        for old, new, error in (
            ("case name | input", "case name | case name", "duplicate column"),
            ("case name | input", "          | input", "empty column"),
            ("| one       | 1", "| 1", "expected 3 cells"),
            ("1   |", "1   ", "expected a pipe-delimited row"),
            ("| one       |", "|           |", "empty example value"),
        ):
            with self.subTest(new=new):
                self.bad(error, spec=SPEC + OUTLINE.replace(old, new))

    def test_every_example_table_binds_placeholders_in_the_title_and_steps(self):
        self.bad("<case name>", spec=SPEC + OUTLINE.replace("| case name |", "| label     |"))
        self.bad("<sum>", spec=SPEC + OUTLINE.replace("| sum |", "| result |"))
        self.bad("<case name>", spec=SPEC + OUTLINE + "\n  Examples:\n    | input | sum |\n    | 3 | 3 |\n")

    def test_examples_are_only_for_an_outline(self):
        self.bad("Examples: belongs to a Scenario Outline", spec=SPEC + OUTLINE.replace("Scenario Outline:", "Scenario:"))

    def test_evidence_is_required(self):
        self.bad("needs one '# Evidence", spec=SPEC.replace("  # Evidence [TRACED]: client 0x1.\n", ""))

    def test_label_must_be_known(self):
        self.bad("evidence label must be", spec=SPEC.replace("[TRACED]: client 0x1", "[PROVEN]: client 0x1"))

    def test_then_is_required(self):
        self.bad("has no Then", spec=SPEC.replace("    Then the sum is 2\n", ""))

    def test_id_used_twice_in_a_file(self):
        self.bad("is used twice", spec=SPEC.replace("@ADD-ONE-002", "@ADD-ONE-001"))

    def test_id_used_in_two_files(self):
        self.bad("is also in", extra={"specs/demo/other.feature": SPEC})

    def test_cited_id_must_exist(self):
        self.bad("which no spec has", tests=TESTS.replace("ADD-ONE-001", "ADD-ONE-009"))

    def test_citation_must_sit_above_a_test(self):
        self.bad("must sit above a test", tests=TESTS + "\n// Spec: ADD-ONE-003\nfn helper() {}\n")

    def test_citation_form(self):
        self.bad("write '// Spec: ID'", tests=TESTS.replace("(partly: only the sign is asserted)", "partial"))

    def test_partial_citation_explains_the_gap(self):
        for marker in ("(partly)", "(partly: )"):
            with self.subTest(marker=marker):
                self.bad("write '// Spec: ID'", tests=TESTS.replace("(partly: only the sign is asserted)", marker))

    def test_citation_cannot_drift_to_a_different_test(self):
        self.bad("must sit above a test", tests="// Spec: ADD-ONE-001\nconst X: i32 = 1;\n" + TESTS)
        self.bad("must sit above a test", tests=TESTS.rstrip() + "\n// Spec: ADD-ONE-001")
        self.bad("repeats a scenario", tests="// Spec: ADD-ONE-001\n" + TESTS.lstrip())

    def test_docs_and_blank_lines_between_test_attribute_and_function(self):
        with_docs = TESTS.replace("#[test]\nfn adds_one",
                                  "#[test]\n/// Explains the test.\n\n// An ordinary comment.\n"
                                  "/** Also a doc comment,\nwith a /* nested */ example. */ fn adds_one")
        n, out = self.run_check(tests=with_docs)
        self.assertEqual(n, 0, out)
        self.assertIn("tests citing a spec: 2 of 3", out)
        self.bad("must sit above a test", tests=with_docs.replace("// An ordinary comment.", "const X: i32 = 1;"))

    def test_feature_must_name_the_behaviour_and_evidence(self):
        self.bad("expected one named Feature", spec=SPEC.replace("Feature: Adding", ""))
        self.bad("needs a scenario title", spec=SPEC.replace("Scenario: One and one", "Scenario:"))
        self.bad("has no When", spec=SPEC.replace("    When 1 is added\n", ""))
        self.bad("needs one '# Evidence", spec=SPEC.replace("[TRACED]: client 0x1.", "[TRACED]:"))

    def test_no_feature_at_all(self):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            lines = []
            self.assertGreater(check_specs.check(pathlib.Path(d), out=lines.append), 0)

    def test_stamp_then_any_edit_is_caught(self):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            root = pathlib.Path(d)
            f = root / "specs/demo/adding.feature"
            f.parent.mkdir(parents=True)
            (root / "crates").mkdir()
            f.write_text(SPEC)
            check_specs.stamp(f, "2026-12-07")
            self.assertTrue(f.read_text().startswith("# Status: APPROVED 2026-12-07 "))
            lines = []
            self.assertEqual(check_specs.check(root, out=lines.append), 0, lines)
            f.write_text(f.read_text().replace("the sum is 2", "the sum is 3"))
            lines = []
            self.assertEqual(check_specs.check(root, out=lines.append), 1, lines)
            self.assertIn("changed after it was approved", "\n".join(lines))
            f.write_text(SPEC)
            check_specs.stamp(f, "2026-12-07")
            f.write_text(f.read_text().replace("APPROVED 2026-12-07", "APPROVED 2027-01-01"))
            lines = []
            self.assertEqual(check_specs.check(root, out=lines.append), 1, lines)

    def test_stamp_checks_structure_and_date_without_writing_on_error(self):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            path = pathlib.Path(d) / "adding.feature"
            for text, date, message in (
                (SPEC + OUTLINE.split("    Examples:")[0], "2026-12-07", "needs Examples:"),
                (SPEC, "2026-02-30", "approval date"),
                (SPEC, "20261207", "approval date"),
                (SPEC, "2026-12-07\n", "approval date"),
            ):
                with self.subTest(date=date, message=message):
                    path.write_text(text)
                    with self.assertRaisesRegex(SystemExit, message):
                        check_specs.stamp(path, date)
                    self.assertEqual(path.read_text(), text)

    def test_reapproval_stamps_the_updated_feature(self):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            path = pathlib.Path(d) / "adding.feature"
            path.write_text(SPEC)
            check_specs.stamp(path, "2026-12-07")
            revised = path.read_text().replace("When 1 is added", "When one is added")
            self.bad("changed after it was approved", spec=revised)
            path.write_text(revised)
            check_specs.stamp(path, "2026-12-08")
            approved = path.read_text()
            self.assertTrue(approved.startswith("# Status: APPROVED 2026-12-08 "))
            self.assertEqual(approved.splitlines()[1:], revised.splitlines()[1:])
            n, out = self.run_check(spec=approved)
            self.assertEqual(n, 0, out)

    def test_removed_or_demoted_approval_is_detected_from_the_base(self):
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            root = pathlib.Path(d)
            path = root / "specs/demo/adding.feature"
            path.parent.mkdir(parents=True)
            path.write_text(SPEC)
            check_specs.stamp(path, "2026-12-07")

            def git(*args):
                return subprocess.check_output(["git", "-C", root, *args], stderr=subprocess.STDOUT)

            git("init", "-q")
            git("add", "specs")
            git("-c", "user.name=spec test", "-c", "user.email=spec@example.invalid",
                "-c", "commit.gpgSign=false", "commit", "-qm", "approved fixture")
            base = git("rev-parse", "HEAD").decode().strip()
            errors = []
            check_specs.check_approved_paths(root, base, errors)
            self.assertEqual(errors, [])
            original = path.read_text()
            path.write_text(original.replace("When 1 is added", "When 2 is added"))
            check_specs.stamp(path, "2026-12-08")
            restamped = []
            check_specs.check_approved_paths(root, base, restamped)
            self.assertTrue(any("has changed" in error for error in restamped))
            digest = check_specs.hashlib.sha256(path.read_bytes()).hexdigest()
            amendment = f"specs/demo/adding.feature {digest}"
            check_specs.check_approved_paths(root, base, errors, [amendment])
            self.assertEqual(errors, [])
            path.write_text(path.read_text().replace("When 2 is added", "When 3 is added"))
            check_specs.stamp(path, "2026-12-08")
            stale = []
            check_specs.check_approved_paths(root, base, stale, [amendment])
            self.assertEqual(len(stale), 1)
            path.write_text(SPEC)
            check_specs.check_approved_paths(root, base, errors)
            self.assertEqual(len(errors), 1)
            self.assertIn("returned to draft", errors[0])
            path.unlink()
            git("add", "-u", "specs")
            check_specs.check_approved_paths(root, base, errors)
            self.assertEqual(len(errors), 2)
            self.assertIn("removed", errors[1])


if __name__ == "__main__":
    unittest.main()
