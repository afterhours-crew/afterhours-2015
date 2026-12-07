#!/usr/bin/env -S uv run --offline
# /// script
# requires-python = ">=3.11"
# ///
"""Tests of check_specs.py: uv run --offline tools/specs/test_check_specs.py"""
import pathlib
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
        self.assertIn("scenarios 3: proven 1, partly 1, unproven 1", out)
        self.assertIn("unproven  ADD-ONE-003", out)
        self.assertIn("tests citing a spec: 2 of 3", out)

    def test_status_line_is_required(self):
        self.bad("first line must be", spec=SPEC.replace("# Status: DRAFT (not approved)", "# Status: draft"))

    def test_scenario_needs_an_id(self):
        self.bad("needs exactly one tag", spec=SPEC.replace("  @ADD-ONE-001\n", ""))

    def test_no_second_tag(self):
        self.bad("needs exactly one tag", spec=SPEC.replace("@ADD-ONE-001", "@ADD-ONE-001 @partial"))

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


if __name__ == "__main__":
    unittest.main()
