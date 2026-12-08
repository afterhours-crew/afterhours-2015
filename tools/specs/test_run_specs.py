# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Check that the execution report is strict about missing, duplicate and failed tests."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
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

    def test_installed_fingerprint_can_split_a_libtest_result(self):
        started = "test install::executes_gar_prt_006 ... "
        marker = f"installed content: dir=/test/Need for Speed nfs16_sha256={'a' * 64} builder_revision=48"
        other = "test purchase::executes_gar_prt_008 ... ok\n"
        for status, expected in [("ok", "PASS"), ("FAILED", "FAIL"), ("ignored, fixture", "NOT RUN")]:
            with self.subTest(status=status):
                code, report, _ = self.report(started + f"\n{marker}\n{status}\n" + other,
                                              101 if status == "FAILED" else 0)
                self.assertIn(f"{expected:<8} GAR-PRT-006", report)
                self.assertEqual(code, int(expected != "PASS"))
        for tail in ["", other, "unrelated output\nok\n"]:
            with self.subTest(tail=tail):
                self.assertIn("NOT RUN  GAR-PRT-006", self.report(started + f"\n{marker}\n" + tail)[1])
        self.assertIn("NOT RUN  GAR-PRT-006", self.report(started + "\nunrelated output\nok\n")[1])

    def test_a_complete_log_reports_without_starting_cargo(self):
        temp = TemporaryDirectory(dir=Path(__file__).parent)
        self.addCleanup(temp.cleanup)
        log = Path(temp.name) / "tests-output.log"
        by_file = {"garage.feature": ["GAR-PRT-006", "GAR-PRT-008"]}
        names = {"executes_gar_prt_006", "executes_gar_prt_008"}
        both = ("     Running crates/services/nfs_services (target/debug/deps/nfs_services-0)\n"
                "test garage::unrelated_rule ... ok\ntest purchase::executes_gar_prt_006 ... ok\n")
        for second, expected in [("ok", "PASS"), ("FAILED", "FAIL"), (None, "NOT RUN"),
                                 ("ignored, requires AFTERHOURS_GAME_DIR", "NOT RUN")]:
            log.write_text(both + (f"test purchase::executes_gar_prt_008 ... {second}\n" if second else ""))
            report, errors = StringIO(), StringIO()
            with (patch("run_specs.subprocess.run") as run, redirect_stdout(report), redirect_stderr(errors),
                  patch("run_specs.declared_bindings", return_value=names)):
                code = run_specs.execute(Path.cwd(), by_file, [], results=log)
            run.assert_not_called()
            self.assertEqual(code, int(expected != "PASS"))
            self.assertIn(f"{expected:<8} GAR-PRT-008", report.getvalue())
            self.assertEqual(errors.getvalue(), "")

    def test_external_outline_runs_once_per_row_and_without_an_adapter_stays_unverified(self):
        root = run_specs.review.ROOT
        spec = "specs/story/amy-opening-races.feature"
        rows = run_specs.replay.examples((root / spec).read_text(), "AMY-RACE-002")
        self.assertEqual([r[-1][1] for r in rows], [
            "Amy sends the driver her follow-up invitation for winning the race",
            "Amy sends the driver her follow-up invitation for losing the race"])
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


class SelectionSafetyTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory(dir=Path(__file__).parent)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.specs = self.root / "specs"
        self.specs.mkdir()
        (self.specs / "REGRESSION-BASELINE.md").write_text("")

    def feature(self, name, sid, preamble=""):
        path = self.specs / (name + ".feature")
        path.write_text(f"# Status: DRAFT (not approved)\nFeature: {name}\n{preamble}\n"
                        f"# Evidence [CONSTRUCTED]: fixture.\n@{sid}\nScenario: Select\n"
                        "When I select the offer\nThen I receive the offer\n")
        return path

    def rejected(self, args):
        errors = StringIO()
        with (patch.object(run_specs.review, "ROOT", self.root),
              patch("run_specs.subprocess.run") as launch, redirect_stderr(errors),
              self.assertRaises(SystemExit) as result):
            run_specs.main([str(arg) for arg in args])
        self.assertEqual(result.exception.code, 2)
        launch.assert_not_called()
        return errors.getvalue()

    def test_an_external_draft_is_audited_before_it_enters_the_baseline(self):
        sid = "TST-SEL-002"
        feature = self.feature("solo", sid)
        crates = self.root / "crates"
        crates.mkdir()
        with patch.object(run_specs, "EXTERNAL", {sid}), redirect_stdout(StringIO()):
            self.assertEqual(run_specs.audit(self.root, {}, check_index=True), 0)
            (crates / "duplicate.rs").write_text("fn executes_tst_sel_002() {}")
            with redirect_stderr(StringIO()) as errors:
                self.assertEqual(run_specs.audit(self.root, {}, check_index=True), 1)
            self.assertIn("needs one full executable binding", errors.getvalue())
            feature.unlink()
            with redirect_stderr(StringIO()) as errors:
                self.assertEqual(run_specs.audit(self.root, {}, check_index=True), 1)
            self.assertIn("no scenario in the feature index", errors.getvalue())

    def test_selecting_a_copy_cannot_pass_the_owners_test(self):
        sid = "TST-SEL-001"
        self.feature("original", sid)
        copy = self.feature("selected", sid)
        other = self.feature("other", "TST-SEL-002")
        listing = self.root / "review.txt"
        listing.write_text("specs/selected.feature\n")
        for args in ([copy], [other], ["--id", sid], ["--file-list", listing],
                     ["--portable", copy], ["--check-bindings", copy]):
            with self.subTest(args=args):
                error = self.rejected(args)
                for detail in (sid, "specs/original.feature", "specs/selected.feature"):
                    self.assertIn(detail, error)

    def test_id_filter_must_belong_to_selected_path(self):
        sid = "TST-SEL-001"
        self.feature("original", sid)
        other = self.feature("other", "TST-SEL-002")
        self.assertIn(f"Unknown or excluded scenario: {sid}", self.rejected([other, "--id", sid]))

    def test_full_portable_and_binding_audit_reject_unexecuted_setup(self):
        # This is an external ID: --portable would discard it without preflight.
        sid = "AMY-RACE-001"
        for preamble in ("Background:\nGiven a prior win\n  | wins |\n  | 1 |",
                         "Rule: Already won", "Given a prior win", "And a prior win"):
            path = self.feature("setup", sid, preamble)
            structural = []
            _, cases = run_specs.check_specs.parse_spec(path.read_text(), path.name, structural)
            self.assertIn(sid, cases)
            self.assertEqual(structural, [])
            with self.assertRaisesRegex(ValueError, preamble.splitlines()[0]):
                run_specs.replay.examples(path.read_text(), sid)
            for mode in ([], ["--check-bindings"], ["--portable"]):
                with self.subTest(mode=mode, preamble=preamble):
                    self.assertIn(preamble.splitlines()[0], self.rejected([*mode, path]))

    def test_binding_audit_rejects_an_unsupported_step_or_step_argument(self):
        sid = "TST-SEL-002"
        for added in ("Expect a visible offer", "| cost |", '"""', "Rule: nested"):
            path = self.feature("step", sid)
            path.write_text(path.read_text() + added + "\n")
            self.assertIn(added, self.rejected(["--check-bindings", path]))


if __name__ == "__main__":
    unittest.main()
