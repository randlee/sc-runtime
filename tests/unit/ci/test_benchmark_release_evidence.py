"""Release verification consumes committed campaigns without network or builds."""

import copy
import html
import importlib.machinery
import importlib.util
import json
import os
import sys
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "evidence", ROOT / "scripts/benchmark/check_release_evidence.py"
)
evidence = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(evidence)


class ReleaseEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        shutil.copytree(
            ROOT / "scripts/benchmark",
            self.root / "scripts/benchmark",
            ignore=shutil.ignore_patterns("__pycache__"),
        )
        self.env = {
            "PATH": os.environ.get("PATH", os.defpath),
            "HOME": str(self.root),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_SYSTEM": os.devnull,
            "GIT_TERMINAL_PROMPT": "0",
        }
        if os.name == "nt":
            self.env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
        template = self.root / "empty-git-template"
        template.mkdir()
        self.git("init", "-q", f"--template={template}")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "Evidence test")
        (self.root / ".gitignore").write_text("__pycache__/\n")
        (self.root / "source.rs").write_text("source\n")
        (self.root / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "0.5.0"\n[workspace.dependencies]\nexternal = { version = "0.5.0" }\n'
        )
        (self.root / "Cargo.lock").write_text(
            'version = 4\n\n[[package]]\nname = "local"\nversion = "0.5.0"\n\n[[package]]\nname = "external"\nversion = "0.5.0"\nsource = "registry+https://example.invalid"\n'
        )
        self.commit("source")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.git("tag", "prerelease/v0.5.0")
        self.report_dir = self.root / "site/reports/benchmark-monty"
        self.report_dir.mkdir(parents=True)
        original = (
            ROOT / "site/reports/benchmark-monty/20261028T230213Z-Mac.campaign.json"
        )
        self.payload = json.loads(original.read_text())
        # The stored campaign predates the toolchain bump; give it the required rustc.
        self.payload["rustc"] = self.payload["rustc"].replace(
            self.payload["rustc"].split()[1], evidence.RUSTC_VERSION, 1
        )
        self.payload.update(
            host="rand-m5",
            campaign_id="20261028T230213Z-rand-m5",
            git_sha=self.source,
            report_html="20261028T230213Z-rand-m5.html",
            sc_compose_cli_version="sc-compose 1.9.0",
            python_sc_compose_version="1.9.0",
        )
        self.json_path = self.report_dir / (
            self.payload["campaign_id"] + ".campaign.json"
        )
        self.save()
        self.commit("evidence")

    def git(self, *args):
        return subprocess.run(
            ["git", *args],
            cwd=self.root,
            env=self.env,
            text=True,
            capture_output=True,
            check=True,
            timeout=30,
        ).stdout

    def verify(self):
        # The verifier itself starts git: run it in a child with the same declared
        # environment instead of mutating this test process's global environment.
        code = """import importlib.util, json, sys
from pathlib import Path
spec = importlib.util.spec_from_file_location('evidence_child', sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
try:
    print(json.dumps({'result': module.verify(Path(sys.argv[2]), 'prerelease/v0.5.0', require_sqlite=False)}))
except module.EvidenceError as error:
    print(json.dumps({'error': str(error)}))
"""
        result = subprocess.run(
            [sys.executable, "-c", code, str(SPEC.origin), str(self.root)],
            cwd=self.root,
            env=self.env,
            text=True,
            capture_output=True,
            check=True,
            timeout=30,
        )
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
            module.render_campaign_html(self.payload).encode("utf-8")
        )
        try:
            module.write_index(self.report_dir)
        except module.CampaignError:
            pass  # Malformed fixtures must fail verification, not fixture setup.

    def rejects(self, text):
        with self.assertRaisesRegex(evidence.EvidenceError, text):
            self.verify()

    def test_parent_git_configuration_cannot_change_fixture_or_verifier(self):
        env = dict(
            self.env,
            GIT_CONFIG_COUNT="1",
            GIT_CONFIG_KEY_0="commit.gpgSign",
            GIT_CONFIG_VALUE_0="true",
        )
        result = subprocess.run(
            [
                sys.executable,
                "-m",
                "unittest",
                "tests.unit.ci.test_benchmark_release_evidence.ReleaseEvidenceTests."
                "test_metadata_only_malformed_and_contradictory_html_are_rejected",
            ],
            cwd=ROOT,
            env=env,
            text=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_report_only_commit_is_accepted(self):
        result = self.verify()
        self.assertEqual(len(result), 1)
        self.assertIn(self.source, result[0])
        self.assertIn("MEASURED", result[0])

    def test_actual_producer_publish_verifier_preserves_legacy_bytes(self):
        from datetime import datetime, timezone

        spec = importlib.util.spec_from_file_location(
            "producer", self.root / "scripts/benchmark/monty/campaign.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        for name in ("20261028T230213Z-Mac.campaign.json", "20261028T230213Z-Mac.html"):
            shutil.copyfile(
                ROOT / "site/reports/benchmark-monty" / name, self.report_dir / name
            )
        historical = {
            p.name: p.read_bytes()
            for p in self.report_dir.iterdir()
            if p.name != "index.html"
        }
        harness = copy.deepcopy(self.payload)
        harness["schema"] = module.HARNESS_SCHEMA
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "raw.html"
            raw.write_text("<p>Campaign status: FAIL. All measurements failed.</p>")
            produced = module.package_campaign(
                report_dir=self.report_dir,
                harness=harness,
                html_path=raw,
                host="rand-m5",
                git_revision=self.source,
                rustc_version=self.payload["rustc"],
                python_sc_compose_version="1.9.0",
                when=datetime(2026, 10, 29, 23, 2, 13, tzinfo=timezone.utc),
            )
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

    def test_unrelated_squash_history_without_tag_ancestry_is_rejected(self):
        self.git("checkout", "--orphan", "squashed")
        self.commit("squash source and evidence")
        unrelated = subprocess.run(
            ["git", "merge-base", "--is-ancestor", self.source, "HEAD"],
            cwd=self.root,
            env=self.env,
            check=False,
            timeout=30,
        )
        self.assertNotEqual(unrelated.returncode, 0)
        self.rejects("prerelease tag is not an ancestor")

    def test_publishing_only_changes_do_not_invalidate_tagged_measurement(self):
        workflow = self.root / ".github/workflows/release.yml"
        workflow.parent.mkdir(parents=True)
        workflow.write_text("name: publish\n")
        script = self.root / "scripts/publish.py"
        script.write_text("print('publish')\n")
        self.commit("change publishing workflow only")
        self.assertEqual(len(self.verify()), 1)

    def test_lockstep_version_bump_is_non_material_but_external_dependency_is_not(self):
        cargo = self.root / "Cargo.toml"
        lock = self.root / "Cargo.lock"
        cargo.write_text(
            cargo.read_text().replace('version = "0.5.0"', 'version = "0.5.1"', 1)
        )
        lock.write_text(
            lock.read_text().replace('version = "0.5.0"', 'version = "0.5.1"', 1)
        )
        self.commit("workspace patch version only")
        self.assertEqual(len(self.verify()), 1)
        cargo.write_text(
            cargo.read_text().replace(
                'external = { version = "0.5.0" }', 'external = { version = "0.5.1" }'
            )
        )
        self.commit("change external dependency")
        self.rejects("differs from measured source")

    def test_older_ancestral_tag_remains_eligible_after_later_version_tag(self):
        cargo = self.root / "Cargo.toml"
        lock = self.root / "Cargo.lock"
        cargo.write_text(
            cargo.read_text().replace('version = "0.5.0"', 'version = "0.5.1"', 1)
        )
        lock.write_text(
            lock.read_text().replace('version = "0.5.0"', 'version = "0.5.1"', 1)
        )
        self.commit("patch bump before new prerelease")
        self.git("tag", "prerelease/v0.5.1")
        result = evidence.verify_ancestral(self.root, require_sqlite=False)
        self.assertIn("prerelease=prerelease/v0.5.0", result)

    def test_release_version_must_match_latest_ancestral_prerelease(self):
        self.git("tag", "prerelease/v0.5.1")
        with self.assertRaisesRegex(
            evidence.EvidenceError, "release version must match"
        ):
            evidence.verify_ancestral(self.root, require_sqlite=False)

    def test_removed_legacy_dispatchers_are_not_material_inputs(self):
        legacy = self.root / "scripts/benchmark/justfile"
        legacy.write_text("# old dispatcher\n")
        self.commit("old dispatcher present")
        measured = self.git("rev-parse", "HEAD").strip()
        self.git("rm", str(legacy.relative_to(self.root)))
        self.commit("remove old dispatcher")
        self.assertTrue(
            evidence.source_equivalent(self.root, measured, set(), measured)
        )

    def test_subsystem_dependency_closure_scopes_material_source(self):
        for name, dependency in (
            ("sc-cron", "sc-command"),
            ("sc-command", None),
            ("sc-storage", None),
            ("sc-runtime-db-sqlite", "sc-storage"),
        ):
            manifest = self.root / "crates" / name / "Cargo.toml"
            manifest.parent.mkdir(parents=True, exist_ok=True)
            manifest.write_text(
                f'[package]\nname = "{name}"\nversion = "0.1.0"\n'
                + (f'[dependencies]\n{dependency} = "*"\n' if dependency else "")
            )
        monty = evidence.workspace_closure(self.root, "monty")
        sqlite = evidence.workspace_closure(self.root, "sqlite")
        self.assertTrue(
            evidence.material_input("crates/sc-command/src/lib.rs", "monty", monty)
        )
        self.assertFalse(
            evidence.material_input("crates/sc-command/src/lib.rs", "sqlite", sqlite)
        )
        self.assertTrue(
            evidence.material_input("crates/sc-storage/src/lib.rs", "sqlite", sqlite)
        )
        self.assertFalse(
            evidence.material_input(
                "scripts/benchmark/sqlite/paired.py", "monty", monty
            )
        )
        self.assertTrue(evidence.material_input("Cargo.lock", "monty", monty))
        self.assertTrue(
            evidence.material_input("crates/sc-command/Cargo.toml", "sqlite", sqlite)
        )

    def test_renderer_only_change_keeps_original_html_verifiable(self):
        renderer = self.root / "scripts/benchmark/render_report.py"
        renderer.write_text(
            renderer.read_text().replace("Monty benchmark", "Monty report")
        )
        self.commit("presentation only")
        self.assertEqual(len(self.verify()), 1)

    def test_report_existing_at_tag_is_rejected(self):
        self.git("tag", "-f", "prerelease/v0.5.0")
        self.rejects("differs from measured source")

    def test_sqlite_full_evidence_and_raw_tampering(self):
        archived = self.root / "scripts/benchmark/sqlite/paired.py"
        tag = self.source
        loader = importlib.machinery.SourceFileLoader(
            "sqlite_test_policy", str(archived)
        )
        spec = importlib.util.spec_from_loader(loader.name, loader)
        module = importlib.util.module_from_spec(spec)
        loader.exec_module(module)
        render_loader = importlib.machinery.SourceFileLoader(
            "sqlite_test_render", str(archived.parent / "render.py")
        )
        render_spec = importlib.util.spec_from_loader(render_loader.name, render_loader)
        renderer = importlib.util.module_from_spec(render_spec)
        render_loader.exec_module(renderer)
        reports = self.root / "site/reports/benchmark-sqlite"
        reports.mkdir(parents=True)
        name = "20261206T123456123456Z.campaign.json"
        sample_name = name.replace(".campaign.json", ".samples.jsonl")
        cases, raw = {}, []
        for case in module.CASES:
            runs = {side: [] for side in module.SIDES}
            for side in module.SIDES:
                for rep in range(10):
                    sample = {
                        "admitted": 100,
                        "completed": 100,
                        "rows_found": 100,
                        "errors": 0,
                        "seconds": 20.0,
                        "interval_count": 10,
                        "interval_rates": [100000.0] * 10,
                        "side": side,
                        "case": case,
                        "repetition": rep,
                        "execution_index": rep * 2
                        + (
                            module.SIDES.index(side)
                            if rep % 2 == 0
                            else 1 - module.SIDES.index(side)
                        ),
                    }
                    runs[side].append(sample)
                    raw.append(
                        {**sample, "observed_at_utc": "2026-12-06T12:34:56+00:00"}
                    )
            cases[case] = module.verdict(case, runs)
        payload = {
            "host": "rand-m5",
            "account": "atmbench",
            "controlled_host": True,
            "rustc": "rustc 1.98.1 (fixture)",
            "commits": {"sc-runtime": tag, "atm-core": module.REFERENCE_SHA},
            "probes": {
                "runtime": {"revision": tag, "sha256": "a" * 64},
                "reference": {"revision": module.REFERENCE_SHA, "sha256": "c" * 64},
            },
            "cases": cases,
            "passed": True,
            "raw_samples": sample_name,
        }
        (reports / name).write_text(json.dumps(payload, indent=2) + "\n")
        raw.sort(
            key=lambda row: (module.CASES.index(row["case"]), row["execution_index"])
        )
        (reports / sample_name).write_text(
            "".join(json.dumps(row) + "\n" for row in raw)
        )
        page = name.replace(".campaign.json", ".html")
        (reports / page).write_text(renderer.campaign_html(payload, name, sample_name))
        (reports / "index.html").write_text(renderer.index_html([name]))
        self.commit("SQLite evidence")
        dirs = {"site/reports/benchmark-monty", "site/reports/benchmark-sqlite"}
        self.assertIn("status=PASS", evidence.verify_sqlite(self.root, tag, dirs))
        # A later interrupted attempt from different source must not mask an
        # applicable completed run; its source identity remains in the record.
        source = self.root / "source.rs"
        original_source = source.read_text()
        source.write_text("different source\n")
        self.commit("other measurement source")
        other_sha = self.git("rev-parse", "HEAD").strip()
        source.write_text(original_source)
        self.commit("restore release source")
        other_name = "20261206T123457123456Z.campaign.json"
        other_samples = other_name.replace(".campaign.json", ".samples.jsonl")
        interrupted = {
            "passed": False,
            "commits": {"sc-runtime": other_sha, "atm-core": module.REFERENCE_SHA},
            "raw_samples": other_samples,
        }
        (reports / other_name).write_text(json.dumps(interrupted))
        (reports / other_samples).write_text('{"incomplete": true}\n')
        (reports / other_name.replace(".campaign.json", ".html")).write_text(
            renderer.campaign_html(interrupted, other_name, other_samples)
        )
        (reports / "index.html").write_text(renderer.index_html([name, other_name]))
        self.commit("record interrupted other-source attempt")
        self.assertIn("status=PASS", evidence.verify_sqlite(self.root, tag, dirs))
        interrupted["commits"]["sc-runtime"] = tag
        interrupted["interrupted"] = True
        (reports / other_name).write_text(json.dumps(interrupted))
        (reports / other_name.replace(".campaign.json", ".html")).write_text(
            renderer.campaign_html(interrupted, other_name, other_samples)
        )
        self.commit("record interrupted same-source attempt")
        self.assertIn("status=PASS", evidence.verify_sqlite(self.root, tag, dirs))
        payload["commits"]["atm-core"] = "b" * 40
        payload["probes"]["reference"]["revision"] = "b" * 40
        (reports / name).write_text(json.dumps(payload, indent=2) + "\n")
        self.commit("substitute unapproved reference")
        with self.assertRaisesRegex(evidence.EvidenceError, "pinned reference"):
            evidence.verify_sqlite(self.root, tag, dirs)
        payload["commits"]["atm-core"] = module.REFERENCE_SHA
        payload["probes"]["reference"]["revision"] = module.REFERENCE_SHA
        (reports / name).write_text(json.dumps(payload, indent=2) + "\n")
        self.commit("restore reference")
        raw[0]["completed"] = 99
        (reports / sample_name).write_text(
            "".join(json.dumps(row) + "\n" for row in raw)
        )
        self.commit("tamper raw sample")
        with self.assertRaises(evidence.EvidenceError):
            evidence.verify_sqlite(self.root, tag, dirs)

    def test_same_second_incomplete_attempt_blocks_release(self):
        attempt = self.report_dir / "20261028T230213123456Z-rand-m5.attempt.json"
        attempt.write_text(json.dumps({"git_sha": self.source, "status": "INCOMPLETE"}))
        script = self.root / "scripts/benchmark/monty/campaign.py"
        spec = importlib.util.spec_from_file_location("fixture_attempt", script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        module.write_index(self.report_dir)
        self.commit("record failed attempt")
        self.rejects("same-second or newer applicable Monty attempt is incomplete")

    def test_old_compose_cli_or_wheel_cannot_qualify(self):
        for key, value in (
            ("sc_compose_cli_version", "sc-compose 1.8.0"),
            ("python_sc_compose_version", "1.7.0"),
        ):
            with self.subTest(key=key):
                original = self.payload[key]
                self.payload[key] = value
                self.save()
                self.commit(f"record old {key}")
                self.rejects("tool metadata")
                self.payload[key] = original
                self.save()
                self.commit(f"restore {key}")

    def test_interrupted_same_source_monty_attempt_keeps_pass(self):
        attempt = self.report_dir / "20261029T120000123456Z-rand-m5.attempt.json"
        attempt.write_text(
            json.dumps(
                {"git_sha": self.source, "status": "INCOMPLETE", "interrupted": True}
            )
        )
        script = self.root / "scripts/benchmark/monty/campaign.py"
        spec = importlib.util.spec_from_file_location(
            "fixture_interrupted_attempt", script
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        module.write_index(self.report_dir)
        self.commit("record interrupted attempt")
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
        for key, value, error in (
            ("git_sha", "f" * 40, "git evidence check failed: rev-parse"),
            ("host", "Mac", "wrong host"),
            ("cargo_profile", "debug", "wrong host"),
            ("rustc", "rustc 1.95.0", "wrong host"),
            ("schema", "unknown", "invalid campaign schema"),
            ("python_sc_compose", False, "wrong host"),
            ("utc", "tomorrow", "invalid campaign UTC"),
            ("status", "PASS", "campaign is not complete"),
        ):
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
            (
                lambda p: p["cases"].append(p["cases"][0]),
                "campaign must contain all five",
            ),
            (
                lambda p: p["cases"][0].update(skipped=True),
                "case skipped or has invalid",
            ),
            (
                lambda p: p["cases"][0].update(ms_per_run=-1),
                "case skipped or has invalid",
            ),
            (
                lambda p: p["cases"][0].update(ms_per_run=float("nan")),
                "case skipped or has invalid",
            ),
            (
                lambda p: p["cases"][0].update(timed_iters=0),
                "case skipped or has invalid",
            ),
            (lambda p: p["cases"][0].update(total_ms=1), "case totals do not match"),
            (
                lambda p: p["cases"][0].update(status="FAIL"),
                "case status does not match",
            ),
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
        metadata = " ".join(
            str(self.payload[key])
            for key in ("campaign_id", "host", "git_sha", "rustc")
        )
        rss = self.payload["cases"][0]["subprocess_rss_bytes"] / 1048576
        expected = "HTML twin differs from complete canonical campaign rendering"
        mutations = [
            (metadata, expected),
            (
                canonical.replace(
                    f"{self.payload['cases'][0]['ms_per_run']:.6f} ms",
                    "999999.000000 ms",
                    1,
                ),
                expected,
            ),
            (canonical.replace("</td>", "</div>", 1), expected),
            (canonical.replace("30 + 1 warmup", "3000 + 1 warmup", 1), expected),
            (canonical.replace(f"{rss:.2f} MiB", "99999 MiB", 1), expected),
            (
                canonical.replace(
                    "<h2>Results</h2>",
                    "<h2>Results</h2><p>Campaign status: FAIL. All measurements failed.</p>",
                ),
                expected,
            ),
            (
                canonical.replace("</body>", "<p>arbitrary visible text</p></body>"),
                expected,
            ),
            (
                canonical.replace(
                    "</head>", "<style>body { display: none; }</style></head>"
                ),
                expected,
            ),
            (
                canonical.replace(
                    "</body>", "<script>alert('false result')</script></body>"
                ),
                expected,
            ),
            (canonical[:-10], expected),
            (canonical + "\n", expected),
        ]
        for page, error in mutations:
            with self.subTest(error=error, page=page[:100]):
                self.assertNotEqual(
                    page, canonical, "mutation must change canonical HTML"
                )
                self.assertNotEqual(
                    page, path.read_text(), "mutation must change the previous fixture"
                )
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
        self.git("tag", "-f", "prerelease/v0.5.0")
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
            self.payload.update(
                campaign_id="20261029T230213Z-rand-m5",
                utc="2026-10-29T23:02:13Z",
                report_html="20261029T230213Z-rand-m5.html",
                status=kind,
            )
            self.json_path = self.report_dir / (
                self.payload["campaign_id"] + ".campaign.json"
            )
            if kind == "FAIL":
                self.payload["cases"][0].update(
                    ms_per_run=101, total_ms=3030, status="FAIL"
                )
            elif kind == "INCOMPLETE":
                self.payload["cases"][0].update(skipped=True, status="SKIPPED")
            else:
                self.payload["cases"].pop()
            self.save()
            self.commit("later applicable negative campaign")
            self.rejects(
                {
                    "FAIL": "campaign is not complete",
                    "INCOMPLETE": "case skipped or has invalid",
                    "malformed": "campaign must contain all five",
                }[kind]
            )

    def test_inapplicable_newer_failure_does_not_hide_current_source_evidence(self):
        original = copy.deepcopy(self.payload)
        (self.root / "source.rs").write_text("new source\n")
        self.commit("new source")
        self.git("tag", "-f", "prerelease/v0.5.0")
        self.source = self.git("rev-parse", "HEAD").strip()
        self.payload.update(
            campaign_id="20261029T230213Z-rand-m5",
            utc="2026-10-29T23:02:13Z",
            report_html="20261029T230213Z-rand-m5.html",
            git_sha=self.source,
        )
        self.json_path = self.report_dir / (
            self.payload["campaign_id"] + ".campaign.json"
        )
        self.save()
        self.commit("new source measured")
        self.payload = original
        self.payload.update(
            campaign_id="20261030T230213Z-rand-m5",
            utc="2026-10-30T23:02:13Z",
            report_html="20261030T230213Z-rand-m5.html",
            status="FAIL",
        )
        self.json_path = self.report_dir / (
            self.payload["campaign_id"] + ".campaign.json"
        )
        self.save()
        self.commit("historical old-source failure submitted later")
        self.assertIn(self.source, self.verify()[0])

    def test_existing_campaign_cannot_be_rewritten_after_measurement(self):
        # Evidence that existed at the measured source must remain immutable.
        self.payload["git_sha"] = self.git("rev-parse", "HEAD").strip()
        self.save()
        self.commit("rewrite existing campaign")
        self.rejects("differs from measured source")


if __name__ == "__main__":
    unittest.main()
