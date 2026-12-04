"""Release verification consumes committed campaigns without network or builds."""
import copy
import importlib.util
import json
import os
import sys
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
FAILURE_GUARD = 120
USE_FIXTURE_ENV = object()
SPEC = importlib.util.spec_from_file_location("evidence", ROOT / "scripts/benchmark/check_release_evidence.py")
evidence = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(evidence)


class ReleaseEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        # The historical cases exercise a Monty-only repository. Multi-subsystem
        # cases below add cron explicitly and verify both contracts together.
        shutil.copytree(ROOT / "scripts/benchmark", self.root / "scripts/benchmark", ignore=shutil.ignore_patterns("__pycache__", "cron"))
        self.env = {"PATH": os.environ.get("PATH", os.defpath), "HOME": str(self.root),
                    "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
                    "GIT_CONFIG_SYSTEM": os.devnull, "GIT_TERMINAL_PROMPT": "0"}
        if os.name == "nt":
            self.env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
        template = self.root / "empty-git-template"
        template.mkdir()
        self.git("init", "-q", f"--template={template}")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "Evidence test")
        (self.root / ".gitignore").write_text("__pycache__/\n")
        (self.root / "source.rs").write_text("source\n")
        self.commit("source")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.report_dir = self.root / "site/reports/benchmark-monty"
        self.report_dir.mkdir(parents=True)
        original = ROOT / "site/reports/benchmark-monty/20261028T230213Z-Mac.campaign.json"
        self.payload = json.loads(original.read_text())
        # The stored campaign predates the toolchain bump; give it the required rustc.
        self.payload["rustc"] = self.payload["rustc"].replace(
            self.payload["rustc"].split()[1], evidence.RUSTC_VERSION, 1)
        self.payload.update(host="rand-m5", campaign_id="20261028T230213Z-rand-m5", git_sha=self.source,
                            report_html="20261028T230213Z-rand-m5.html")
        self.json_path = self.report_dir / (self.payload["campaign_id"] + ".campaign.json")
        self.save()
        self.commit("evidence")

    def run_guarded(self, command, **kwargs):
        try:
            return subprocess.run(command, timeout=FAILURE_GUARD, **kwargs)
        except subprocess.TimeoutExpired as error:
            self.fail(f"command exceeded {FAILURE_GUARD}s: {error.cmd}")

    def run_git(self, *args, env=USE_FIXTURE_ENV, check=True):
        child_env = self.env if env is USE_FIXTURE_ENV else env
        return self.run_guarded(["git", *args], cwd=self.root, env=child_env,
                                text=True, capture_output=True, check=check)

    def git(self, *args):
        return self.run_git(*args).stdout

    def verify(self):
        # The verifier itself starts git: run it in a child with the same declared
        # environment instead of mutating this test process's global environment.
        code = """import importlib.util, json, sys
from pathlib import Path
spec = importlib.util.spec_from_file_location('evidence_child', sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
try:
    print(json.dumps({'result': module.verify(Path(sys.argv[2]))}))
except module.EvidenceError as error:
    print(json.dumps({'error': str(error)}))
"""
        result = self.run_guarded([sys.executable, "-c", code, str(SPEC.origin), str(self.root)],
                                  cwd=self.root, env=self.env, text=True, capture_output=True,
                                  check=True)
        payload = json.loads(result.stdout)
        if "error" in payload:
            raise evidence.EvidenceError(payload["error"])
        return payload["result"]

    def commit(self, message):
        self.git("add", ".")
        self.git("commit", "-qm", message)

    def save(self):
        self.json_path.write_text(json.dumps(self.payload))
        script = self.root / "scripts/benchmark/monty/campaign.py"
        spec = importlib.util.spec_from_file_location("fixture_campaign", script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        (self.report_dir / self.payload["report_html"]).write_bytes(
            module.render_campaign_html(self.payload).encode("utf-8"))
        try:
            module.write_index(self.report_dir)
        except module.CampaignError:
            pass  # Malformed fixtures must fail verification, not fixture setup.

    def rejects(self, text):
        with self.assertRaisesRegex(evidence.EvidenceError, text):
            self.verify()

    def test_parent_git_configuration_cannot_change_fixture_or_verifier(self):
        hostile = {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "commit.gpgSign",
                   "GIT_CONFIG_VALUE_0": "true"}
        with mock.patch.dict(os.environ, hostile):
            inherited = self.run_git("config", "--get", "commit.gpgSign", env=None, check=False)
            sanitized = self.run_git("config", "--get", "commit.gpgSign", check=False)
            self.assertEqual((inherited.returncode, inherited.stdout.strip()), (0, "true"))
            self.assertNotEqual(sanitized.returncode, 0)

            # Both helpers pass the minimal fixture environment explicitly, so
            # a hostile configuration inherited by this process cannot affect
            # fixture commits or the verifier's Git subprocesses.
            self.git("commit", "--allow-empty", "-qm", "commit under hostile parent Git configuration")
            self.assertEqual(len(self.verify()), 1)

    def test_report_only_commit_is_accepted(self):
        result = self.verify()
        self.assertEqual(len(result), 1)
        self.assertIn(self.source, result[0])
        self.assertIn("MEASURED", result[0])

    def test_actual_producer_publish_verifier_preserves_legacy_bytes(self):
        from datetime import datetime, timezone
        spec = importlib.util.spec_from_file_location("producer", self.root / "scripts/benchmark/monty/campaign.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        for name in ("20261028T230213Z-Mac.campaign.json", "20261028T230213Z-Mac.html"):
            shutil.copyfile(ROOT / "site/reports/benchmark-monty" / name, self.report_dir / name)
        historical = {p.name: p.read_bytes() for p in self.report_dir.iterdir() if p.name != "index.html"}
        harness = copy.deepcopy(self.payload)
        harness["schema"] = module.HARNESS_SCHEMA
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "raw.html"
            raw.write_text("<p>Campaign status: FAIL. All measurements failed.</p>")
            produced = module.package_campaign(report_dir=self.report_dir, harness=harness,
                html_path=raw, host="rand-m5", git_revision=self.source,
                rustc_version=self.payload["rustc"], when=datetime(2026, 10, 29, 23, 2, 13, tzinfo=timezone.utc))
        report = self.report_dir / produced["report_html"]
        before = report.read_bytes()
        self.assertEqual(before, module.render_campaign_html(produced).encode("utf-8"))
        self.assertNotIn(b"All measurements failed", before)
        module.index_only(self.report_dir)
        module.publish(self.report_dir)
        self.assertEqual(report.read_bytes(), before)
        for name, data in historical.items():
            self.assertEqual((self.report_dir / name).read_bytes(), data)
        self.commit("actual producer and publish evidence")
        self.assertIn(produced["campaign_id"], self.verify()[0])

    def test_squash_history_with_identical_source_is_accepted(self):
        self.git("checkout", "--orphan", "squashed")
        self.commit("squash source and evidence")
        unrelated = self.run_git("merge-base", "--is-ancestor", self.source, "HEAD", check=False)
        self.assertNotEqual(unrelated.returncode, 0)
        self.assertEqual(len(self.verify()), 1)

    def test_changed_source_and_baseline_invalidate_evidence(self):
        for relative in ("source.rs", "scripts/benchmark/monty/baselines.json"):
            with self.subTest(path=relative):
                path = self.root / relative
                previous = path.read_text()
                path.write_text(previous + "\n")
                self.commit("changed release input")
                self.rejects("differs from measured source")
                path.write_text(previous)
                self.commit("restore exact release input")
                self.assertEqual(len(self.verify()), 1)

    def test_unknown_source_and_bad_metadata_are_rejected(self):
        for key, value, error in (("git_sha", "f" * 40, "git evidence check failed: fetch"),
                                  ("host", "Mac", "wrong host"), ("cargo_profile", "debug", "wrong host"),
                                  ("rustc", "rustc 1.95.0", "wrong host"), ("schema", "unknown", "schema must be"),
                                  ("python_sc_compose", False, "wrong host"), ("utc", "tomorrow", "invalid campaign UTC"),
                                  ("status", "PASS", "campaign is not complete")):
            with self.subTest(key=key):
                original = self.payload[key]
                self.payload[key] = value
                self.save()
                self.commit("bad metadata")
                self.rejects(error)
                self.payload[key] = original
                self.save()
                self.commit("restore metadata")

    def test_missing_case_skips_and_bad_measurements_are_rejected(self):
        original = copy.deepcopy(self.payload)
        mutations = [
            (lambda p: p["cases"].pop(), "campaign must contain all five"),
            (lambda p: p["cases"].append(p["cases"][0]), "campaign must contain all five"),
            (lambda p: p["cases"][0].update(skipped=True), "case skipped or has invalid"),
            (lambda p: p["cases"][0].update(ms_per_run=-1), "case skipped or has invalid"),
            (lambda p: p["cases"][0].update(ms_per_run=float("nan")), "case skipped or has invalid"),
            (lambda p: p["cases"][0].update(timed_iters=0), "case skipped or has invalid"),
            (lambda p: p["cases"][0].update(total_ms=1), "case totals do not match"),
            (lambda p: p["cases"][0].update(status="FAIL"), "case status does not match"),
            (lambda p: p.update(status="FAIL"), "campaign is not complete"),
            (lambda p: p.update(status="INCOMPLETE"), "campaign is not complete"),
        ]
        for mutate, error in mutations:
            self.payload = copy.deepcopy(original)
            mutate(self.payload)
            self.save()
            self.commit("bad measurement")
            self.rejects(error)

    def test_untracked_and_dirty_evidence_are_rejected(self):
        (self.report_dir / "untracked.html").write_text("untracked")
        self.rejects("untracked")
        (self.report_dir / "untracked.html").unlink()
        self.json_path.write_text("{}")
        self.rejects("working tree/index")

    def test_missing_html_and_stale_index_are_rejected(self):
        (self.report_dir / self.payload["report_html"]).unlink()
        self.commit("missing html")
        with self.assertRaises(Exception):
            self.verify()
        self.save()
        self.commit("restore")
        (self.report_dir / "index.html").write_text("stale")
        self.commit("stale index")
        with self.assertRaisesRegex(Exception, "stale"):
            self.verify()

    def test_metadata_only_malformed_and_contradictory_html_are_rejected(self):
        path = self.report_dir / self.payload["report_html"]
        canonical = path.read_text()
        metadata = " ".join(str(self.payload[key]) for key in ("campaign_id", "host", "git_sha", "rustc"))
        rss = self.payload["cases"][0]["subprocess_rss_bytes"] / 1048576
        expected = "HTML twin differs from complete canonical campaign rendering"
        mutations = [
            (metadata, expected),
            (canonical.replace(f"{self.payload['cases'][0]['ms_per_run']:.6f} ms", "999999.000000 ms", 1), expected),
            (canonical.replace("</td>", "</div>", 1), expected),
            (canonical.replace("30 + 1 warmup", "3000 + 1 warmup", 1), expected),
            (canonical.replace(f"{rss:.2f} MiB", "99999 MiB", 1), expected),
            (canonical.replace("<h2>Results</h2>", "<h2>Results</h2><p>Campaign status: FAIL. All measurements failed.</p>"), expected),
            (canonical.replace("</body>", "<p>arbitrary visible text</p></body>"), expected),
            (canonical.replace("</head>", "<style>body { display: none; }</style></head>"), expected),
            (canonical.replace("</body>", "<script>alert('false result')</script></body>"), expected),
            (canonical[:-10], expected),
            (canonical + "\n", expected),
        ]
        for page, error in mutations:
            with self.subTest(error=error, page=page[:100]):
                self.assertNotEqual(page, canonical, "mutation must change canonical HTML")
                self.assertNotEqual(page, path.read_text(), "mutation must change the previous fixture")
                path.write_text(page)
                self.commit("corrupt real canonical HTML")
                self.rejects(error)

    def test_newest_applicable_failure_blocks_older_pass(self):
        self.git("rm", "-r", "site/reports/benchmark-monty")
        baseline_path = self.root / "scripts/benchmark/monty/baselines.json"
        baseline = json.loads(baseline_path.read_text())
        for spec in baseline["cases"].values():
            spec["max_ms_per_run"] = 100
        baseline_path.write_text(json.dumps(baseline))
        self.commit("measurement source with ratified test ceilings")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.report_dir.mkdir(parents=True)
        self.payload["git_sha"] = self.source
        self.payload["status"] = "PASS"
        for case in self.payload["cases"]:
            case.update(max_ms_per_run=100, status="PASS")
        self.save()
        self.commit("older passing campaign")
        self.assertEqual(len(self.verify()), 1)
        older = copy.deepcopy(self.payload)
        for kind in ("FAIL", "INCOMPLETE", "malformed"):
            self.payload = copy.deepcopy(older)
            self.payload.update(campaign_id="20261029T230213Z-rand-m5", utc="2026-10-29T23:02:13Z",
                                report_html="20261029T230213Z-rand-m5.html", status=kind)
            self.json_path = self.report_dir / (self.payload["campaign_id"] + ".campaign.json")
            if kind == "FAIL":
                self.payload["cases"][0].update(ms_per_run=101, total_ms=3030, status="FAIL")
            elif kind == "INCOMPLETE":
                self.payload["cases"][0].update(skipped=True, status="SKIPPED")
            else:
                self.payload["cases"].pop()
            self.save()
            self.commit("later applicable negative campaign")
            self.rejects({"FAIL": "campaign is not complete", "INCOMPLETE": "case skipped or has invalid",
                          "malformed": "campaign must contain all five"}[kind])

    def test_inapplicable_newer_failure_does_not_hide_current_source_evidence(self):
        original = copy.deepcopy(self.payload)
        (self.root / "source.rs").write_text("new source\n")
        self.commit("new source")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.payload.update(campaign_id="20261029T230213Z-rand-m5", utc="2026-10-29T23:02:13Z",
                            report_html="20261029T230213Z-rand-m5.html", git_sha=self.source)
        self.json_path = self.report_dir / (self.payload["campaign_id"] + ".campaign.json")
        self.save()
        self.commit("new source measured")
        self.payload = original
        self.payload.update(campaign_id="20261030T230213Z-rand-m5", utc="2026-10-30T23:02:13Z",
                            report_html="20261030T230213Z-rand-m5.html", status="FAIL")
        self.json_path = self.report_dir / (self.payload["campaign_id"] + ".campaign.json")
        self.save()
        self.commit("historical old-source failure submitted later")
        self.assertIn(self.source, self.verify()[0])

    def test_existing_campaign_cannot_be_rewritten_after_measurement(self):
        # Evidence that existed at the measured source must remain immutable.
        self.payload["git_sha"] = self.git("rev-parse", "HEAD").strip()
        self.save()
        self.commit("rewrite existing campaign")
        self.rejects("differs from measured source")

    def enable_cron(self):
        from datetime import datetime, timezone
        self.git("rm", "-r", "site/reports/benchmark-monty")
        shutil.copytree(ROOT / "scripts/benchmark/cron", self.root / "scripts/benchmark/cron",
                        ignore=shutil.ignore_patterns("__pycache__"))
        self.commit("source with cron subsystem")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.report_dir.mkdir(parents=True)
        self.payload["git_sha"] = self.source
        self.save()
        script = self.root / "scripts/benchmark/cron/campaign.py"
        spec = importlib.util.spec_from_file_location("fixture_cron", script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        report_dir = self.root / "site/reports/benchmark-cron"
        cases = []
        for rows in (1, 100, 1000):
            cases.append(dict(id=f"dispatch_due_{rows}", due_rows=rows, timed_iters=101,
                              warmup_iters=5, median_ms_per_run=1.0, ms_per_run=1.2,
                              min_ms_per_run=0.5, max_ms_per_run_observed=2.0, total_ms=121.2,
                              store_calls_per_run=dict(list_active=1, get=0, set_next=2*rows,
                                                       record_run=rows, stop=0, disable=0)))
        harness = dict(schema=module.HARNESS_SCHEMA, cargo_profile="release",
                       runtime="tokio current_thread; store calls on the blocking pool",
                       inputs={"clock": "ManualClock, advanced 60 s before each run_due",
                               "jitter": "SeqJitter::default() (zero)", "expression": "0 * * * * *",
                               "job": "returns RunOutcome::Ok at once; stop check continues",
                               "store": "in-memory double, no I/O"}, cases=cases)
        payload = module.package_campaign(report_dir=report_dir, harness=harness, host="rand-m5",
            user="atmbench", git_revision=self.source, rustc_version="rustc 1.98.1 (fixture)",
            source={"baseline_sha": self.source, "equivalent": True, "dirty": False,
                    "paths_outside_harness": []}, baselines=module.load_baselines(),
            when=datetime(2026, 12, 3, 18, 0, tzinfo=timezone.utc))
        self.commit("monty and cron evidence")
        return module, report_dir, payload

    def test_cron_and_monty_require_separate_complete_evidence(self):
        _, report_dir, payload = self.enable_cron()
        receipts = self.verify()
        self.assertEqual(len(receipts), 2)
        self.assertTrue(any("benchmark-cron" in receipt and payload["campaign_id"] in receipt for receipt in receipts))
        self.assertTrue(any("benchmark-monty" in receipt for receipt in receipts))
        self.git("rm", "-r", str(report_dir.relative_to(self.root)))
        self.commit("remove cron evidence")
        self.rejects("committed benchmark reports are missing")

    def test_cron_contract_rejects_invalid_or_inconsistent_campaigns(self):
        module, report_dir, original = self.enable_cron()
        path = report_dir / (original["campaign_id"] + ".campaign.json")
        mutations = [
            (lambda p: p.update(user="developer"), "wrong cron user"),
            (lambda p: p["source"].update(dirty=True), "measured source must be clean"),
            (lambda p: p.update(harness="other"), "wrong cron user"),
            (lambda p: p["inputs"].update(clock="wall"), "controlled inputs"),
            (lambda p: p["cases"].pop(), "three unique"),
            (lambda p: p["cases"][0].update(median_ms_per_run=float("nan")), "invalid measurements"),
            (lambda p: p["cases"][0].update(timed_iters=1), "invalid measurements"),
            (lambda p: p["cases"][0].update(skipped=True), "invalid measurements"),
            (lambda p: p["cases"][0].update(total_ms=1), "inconsistent"),
            (lambda p: p["cases"][0].update(status="PASS"), "status does not match"),
            (lambda p: p.update(status="FAIL"), "not complete"),
        ]
        for mutate, message in mutations:
            with self.subTest(message=message):
                payload = copy.deepcopy(original)
                mutate(payload)
                path.write_text(json.dumps(payload))
                (report_dir / payload["report_html"]).write_text(module.render_campaign_html(payload))
                module.write_index(report_dir)
                self.commit("invalid cron evidence")
                self.rejects(message)

    def test_unmeasured_cron_baseline_does_not_fabricate_evidence(self):
        self.git("rm", "-r", "site/reports/benchmark-monty")
        shutil.copytree(ROOT / "scripts/benchmark/cron", self.root / "scripts/benchmark/cron",
                        ignore=shutil.ignore_patterns("__pycache__"))
        report_dir = self.root / "site/reports/benchmark-cron"
        report_dir.mkdir(parents=True)
        shutil.copyfile(ROOT / "site/reports/benchmark-cron/index.html", report_dir / "index.html")
        self.commit("unmeasured cron source")
        self.rejects("no applicable reviewed-build evidence")

    def test_cron_baseline_rejects_noncontrolled_measurement_and_writer(self):
        module, report_dir, campaign = self.enable_cron()
        campaign["user"] = "randlee"
        with self.assertRaisesRegex(module.CampaignError, "authoritative only"):
            module.baseline_from(campaign, module.load_baselines(), module.BASELINES_PATH)
        with mock.patch.dict(os.environ, {"SC_BENCH_GATE_ALLOW_ANY_HOST": "1"}), \
                mock.patch.object(module, "assert_controlled_identity", side_effect=module.GateHostError("wrong identity")) as identity:
            with self.assertRaisesRegex(module.CampaignError, "wrong identity"):
                module.record_baseline(report_dir, campaign["campaign_id"])
        identity.assert_called_once_with()


if __name__ == "__main__":
    unittest.main()
