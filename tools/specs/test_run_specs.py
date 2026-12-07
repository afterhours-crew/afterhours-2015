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

    def test_selects_individual_scenario_and_rejects_unknown_id(self):
        root = run_specs.review.ROOT
        ids = run_specs.selected_scenarios(root, [], None, ["GAR-PRT-006"])
        self.assertEqual(ids, {"specs/garage/buying-parts.feature": ["GAR-PRT-006"]})
        with self.assertRaisesRegex(ValueError, "Unknown or excluded scenario"):
            run_specs.selected_scenarios(root, [], None, ["TST-NON-999"])


if __name__ == "__main__":
    unittest.main()
