# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Check that the execution report is strict about missing, duplicate and failed tests."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from subprocess import CompletedProcess
import unittest
from unittest.mock import patch

import run_specs


class RunSpecsTest(unittest.TestCase):
    def report(self, output, status=0):
        stdout, stderr = StringIO(), StringIO()
        by_file = {"garage.feature": ["GAR-PRT-006", "GAR-PRT-008"]}
        result = CompletedProcess([], status, stdout=output)
        with (patch("run_specs.subprocess.run", return_value=result) as run,
              patch("run_specs.declared_bindings", return_value={"executes_gar_prt_006"})):
            with redirect_stdout(stdout), redirect_stderr(stderr):
                code = run_specs.execute(Path.cwd(), by_file, [])
        self.assertIn("--include-ignored", run.call_args.args[0])
        return code, stdout.getvalue(), stderr.getvalue()

    def test_requires_an_observed_pass_for_every_selected_id(self):
        first = "test purchase::executes_gar_prt_006 ... ok\n"
        second = "test purchase::executes_gar_prt_008 ... ok\n"
        self.assertEqual(self.report(first + second)[0], 0)
        code, report, _ = self.report(first)
        self.assertEqual(code, 1)
        self.assertIn("UNBOUND  GAR-PRT-008", report)
        self.assertIn("more than one", self.report(first + first + second)[2])

    def test_failed_or_unexecuted_test_cannot_pass(self):
        code, report, _ = self.report("test purchase::executes_gar_prt_006 ... FAILED\n", 101)
        self.assertEqual(code, 1)
        self.assertIn("FAIL     GAR-PRT-006", report)
        self.assertIn("UNBOUND  GAR-PRT-008", report)
        self.assertIn("NOT RUN  GAR-PRT-006", self.report("", 101)[1])

    def test_subcheck_and_platform_exclusion_cannot_pass(self):
        code, report, _ = self.report("test traffic::partial_gar_prt_008 ... ok\n")
        self.assertEqual(code, 1)
        self.assertIn("PARTIAL  GAR-PRT-008", report)
        self.assertIn("NOT RUN  GAR-PRT-006", report)

    def test_passing_primary_requires_every_declared_companion(self):
        names = {"executes_gar_prt_006", "also_gar_prt_006"}
        primary = "test fixture::executes_gar_prt_006 ... ok\n"
        for extra, expected in [("", "NOT RUN"), ("ok", "PASS"), ("FAILED", "FAIL")]:
            output = primary + (f"test receiver::also_gar_prt_006 ... {extra}\n" if extra else "")
            report = StringIO()
            with (patch("run_specs.declared_bindings", return_value=names),
                  patch("run_specs.subprocess.run", return_value=CompletedProcess([], 0, stdout=output)),
                  redirect_stdout(report)):
                result = run_specs.execute(Path.cwd(), {"garage.feature": ["GAR-PRT-006"]}, [])
            self.assertEqual(result, int(expected != "PASS"))
            self.assertIn(f"{expected:<8} GAR-PRT-006", report.getvalue())

    def test_external_outline_runs_once_per_row_and_without_an_adapter_stays_unverified(self):
        root = run_specs.review.ROOT
        spec = "specs/story/amy-opening-races.feature"
        rows = run_specs.replay.examples((root / spec).read_text(), "AMY-RACE-002")
        self.assertEqual([r[-1][1] for r in rows], [
            "the driver receives the good-result story invitation",
            "the driver receives the bad-result story invitation"])
        with patch("run_specs.subprocess.run") as run, redirect_stdout(StringIO()):
            self.assertEqual(run_specs.execute(root, {spec: ["AMY-RACE-002"]}, []), 1)
        run.assert_not_called()

    def test_audit_rejects_a_duplicate_binding_or_orphaned_adapter(self):
        ids = {"specs/test/demo.feature": ["TST-RUN-001"]}
        duplicate = run_specs.Counter(executes_tst_run_001=2)
        with (patch("run_specs.declared_bindings", return_value=duplicate), redirect_stderr(StringIO()) as errors,
              patch("run_specs.review.groups_for", return_value=dict.fromkeys(ids, "baseline")),
              patch("run_specs.EXTERNAL", {"TST-DEL-001"})):
            self.assertEqual(run_specs.audit(Path.cwd(), ids, check_index=True), 1)
        self.assertIn("one full executable binding", errors.getvalue())
        self.assertIn("TST-DEL-001: adapter has no scenario", errors.getvalue())

    def test_selects_individual_scenario_and_rejects_unknown_id(self):
        root = run_specs.review.ROOT
        ids = run_specs.selected_scenarios(root, [], None, ["GAR-PRT-006"])
        self.assertEqual(ids, {"specs/garage/buying-parts.feature": ["GAR-PRT-006"]})
        with self.assertRaisesRegex(ValueError, "Unknown or excluded scenario"):
            run_specs.selected_scenarios(root, [], None, ["TST-NON-999"])


if __name__ == "__main__":
    unittest.main()
