"""Deterministic tests for benchmark entry points and evidence safeguards."""

import contextlib
import hashlib
import importlib.util
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class BenchmarkEntrypoints(unittest.TestCase):
    def test_monty_interrupt_is_recorded(self):
        module = load("monty_interrupted", ROOT / "scripts/benchmark/monty/campaign.py")
        with tempfile.TemporaryDirectory() as tmp:
            reports = Path(tmp)
            with (
                patch.object(module, "REPORT_DIR", reports),
                patch.object(module, "require_committed_reports"),
                patch.object(
                    module, "prepare_bench", return_value=(["unused"], "rustc")
                ),
                patch.object(module, "run_bench", side_effect=KeyboardInterrupt),
                patch.object(module, "git_sha", return_value="a" * 40),
                patch.object(module, "host_label", return_value="rand-m5"),
            ):
                with self.assertRaises(KeyboardInterrupt):
                    module.run_campaign()
            attempt = json.loads(next(reports.glob("*.attempt.json")).read_text())
            self.assertTrue(attempt["interrupted"])
            self.assertEqual(attempt["git_sha"], "a" * 40)

    def test_monty_requires_minimum_cli_and_wheel_versions(self):
        module = load(
            "monty_version_floor", ROOT / "scripts/benchmark/monty/campaign.py"
        )
        for cli, wheel, accepted in (
            ("1.9.0", "1.9.0", True),
            ("2.0.0", "1.10.1", True),
            ("1.8.9", "1.9.0", False),
            ("1.9.0", "1.7.0", False),
            ("1.9.0rc1", "1.9.0", False),
        ):
            results = [
                subprocess.CompletedProcess([], 0, f"sc-compose {cli}\n", ""),
                subprocess.CompletedProcess([], 0, f"{wheel}\n", ""),
            ]
            with (
                self.subTest(cli=cli, wheel=wheel),
                patch.object(module.subprocess, "run", side_effect=results),
            ):
                if accepted:
                    self.assertEqual(module.check_compose_floor(), (cli, wheel))
                else:
                    with self.assertRaisesRegex(module.CampaignError, ">=1.9.0"):
                        module.check_compose_floor()

    def test_help_names_scripts_and_documentation(self):
        for args, expected in (
            ([], ("monty/campaign.py", "sqlite/run.py")),
            (["monty", "--help"], ("benchmark-run/SKILL.md", "monty/campaign.py")),
            (["sqlite", "--help"], ("sqlite-copy.md", "sqlite/build.py")),
            (["sqlite", "--build", "--help"], ("sqlite-copy.md", "reference-source")),
            (
                ["monty", "--remote", "--help"],
                ("run_remote_gate.py", "benchmark-run/SKILL.md"),
            ),
        ):
            run = subprocess.run(
                [sys.executable, str(ROOT / "scripts/benchmark/benchmark.py"), *args],
                capture_output=True,
                text=True,
                check=True,
            )
            for item in expected:
                self.assertIn(item, run.stdout)

    def test_missing_probes_direct_to_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            run = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "scripts/benchmark/sqlite/run.py"),
                    "--probe-dir",
                    tmp,
                ],
                capture_output=True,
                text=True,
            )
        self.assertEqual(run.returncode, 2)
        self.assertIn("just benchmark sqlite --build", run.stderr)
        self.assertIn("sqlite-copy.md", run.stderr)

    def test_failed_measured_campaign_keeps_json_samples_and_html(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for source in (root / "runtime", root / "reference"):
                source.mkdir()
                subprocess.run(["git", "init", "-q", str(source)], check=True)
                subprocess.run(
                    [
                        "git",
                        "-C",
                        str(source),
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.test",
                        "commit",
                        "--allow-empty",
                        "-qm",
                        "source",
                    ],
                    check=True,
                )
            probes = root / "probes"
            metadata = {}
            for side in ("runtime", "reference"):
                binary = probes / f"{side}-harness/target/release/{side}-probe"
                binary.parent.mkdir(parents=True)
                binary.write_text("probe")
                binary.chmod(0o755)
                sha = subprocess.check_output(
                    ["git", "-C", str(root / side), "rev-parse", "HEAD"], text=True
                ).strip()
                metadata[side] = {
                    "revision": sha,
                    "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
                }
            (probes / "probes.json").write_text(json.dumps(metadata))
            runner = root / "runner.py"
            runner.write_text(
                "import json,sys; from pathlib import Path; print('{}', flush=True); Path(sys.argv[sys.argv.index('--output')+1]).write_text(json.dumps({'passed':False})); sys.exit(1)\n"
            )
            module = load("sqlite_run", ROOT / "scripts/benchmark/sqlite/run.py")
            argv = [
                "run.py",
                "--runtime-source",
                str(root / "runtime"),
                "--reference-source",
                str(root / "reference"),
                "--probe-dir",
                str(probes),
            ]
            with (
                patch.object(module, "ROOT", root),
                patch.object(module, "RUNNER", runner),
                patch.object(module, "require_committed_reports"),
                patch.object(module, "check_toolchain"),
                patch.object(module.platform, "node", return_value="rand-m5"),
                patch.object(module.getpass, "getuser", return_value="atmbench"),
                patch.object(
                    module, "REFERENCE_SHA", metadata["reference"]["revision"]
                ),
                patch.object(sys, "argv", argv),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                self.assertEqual(module.main(), 1)
            reports = root / "site/reports/benchmark-sqlite"
            payload = json.loads(next(reports.glob("*.campaign.json")).read_text())
            self.assertFalse(payload["passed"])
            self.assertIn(
                "observed_at_utc",
                json.loads((reports / payload["raw_samples"]).read_text()),
            )
            self.assertEqual(payload["probes"], metadata)
            self.assertEqual(
                payload["commits"]["sc-runtime"], metadata["runtime"]["revision"]
            )
            self.assertEqual(
                payload["commits"]["atm-core"], metadata["reference"]["revision"]
            )
            self.assertTrue(next(reports.glob("*.html")).is_file())
            self.assertTrue((reports / "index.html").is_file())

    def test_sqlite_lock_refresh_only_changes_local_crates(self):
        module = load("sqlite_build", ROOT / "scripts/benchmark/sqlite/build.py")
        original = (
            ROOT / "scripts/benchmark/sqlite/inputs/runtime-lock.toml"
        ).read_text()
        updated = module.runtime_lock_for_version(original, "0.5.1")
        import tomllib

        before, after = (tomllib.loads(text)["package"] for text in (original, updated))
        for left, right in zip(before, after):
            if (
                left["name"] in {"sc-runtime-db-sqlite", "sc-storage"}
                and "source" not in left
            ):
                self.assertEqual(right["version"], "0.5.1")
                self.assertEqual({**left, "version": "0.5.1"}, right)
            else:
                self.assertEqual(left, right)

    def test_monty_wrong_host_refuses_without_attempt_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            module = load(
                "monty_wrong_host", ROOT / "scripts/benchmark/monty/campaign.py"
            )
            with (
                patch.object(module, "REPORT_DIR", root),
                patch.object(module, "require_committed_reports"),
                patch.object(module.platform, "node", return_value="other-host"),
            ):
                with self.assertRaisesRegex(module.CampaignError, "rand-m5"):
                    module.run_campaign()
            self.assertEqual(list(root.iterdir()), [])

    def test_monty_missing_tools_refuse_without_attempt_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            module = load(
                "monty_missing_tools", ROOT / "scripts/benchmark/monty/campaign.py"
            )
            with (
                patch.object(module, "REPORT_DIR", root),
                patch.object(module, "require_committed_reports"),
                patch.object(module.platform, "node", return_value="rand-m5"),
                patch.object(module.getpass, "getuser", return_value="atmbench"),
                patch.object(module.shutil, "which", return_value=None),
            ):
                with self.assertRaisesRegex(module.CampaignError, "Install"):
                    module.run_campaign()
            self.assertEqual(list(root.iterdir()), [])

    def test_wrong_host_refuses_before_recording_a_sqlite_campaign(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            probes = root / "probes"
            for side in ("runtime", "reference"):
                binary = probes / f"{side}-harness/target/release/{side}-probe"
                binary.parent.mkdir(parents=True)
                binary.write_text("probe")
                binary.chmod(0o755)
            module = load("sqlite_wrong_host", ROOT / "scripts/benchmark/sqlite/run.py")
            argv = [
                "run.py",
                "--probe-dir",
                str(probes),
                "--reference-source",
                str(root),
            ]
            with (
                patch.object(module, "ROOT", root),
                patch.object(module.platform, "node", return_value="wrong-host"),
                patch.object(sys, "argv", argv),
                contextlib.redirect_stderr(io.StringIO()) as stderr,
            ):
                self.assertEqual(module.main(), 2)
            self.assertIn("rand-m5", stderr.getvalue())
            self.assertFalse((root / "site/reports/benchmark-sqlite").exists())

    def test_unpushed_evidence_blocks_until_pushed(self):
        module = load("evidence_push", ROOT / "scripts/benchmark/evidence.py")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            remote, work = root / "remote.git", root / "work"
            subprocess.run(["git", "init", "--bare", "-q", str(remote)], check=True)
            subprocess.run(["git", "init", "-q", str(work)], check=True)

            def git(*args):
                return subprocess.run(
                    [
                        "git",
                        "-C",
                        str(work),
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.test",
                        *args,
                    ],
                    check=True,
                    capture_output=True,
                    text=True,
                )

            git("commit", "--allow-empty", "-m", "source")
            git("remote", "add", "origin", str(remote))
            git("push", "-u", "origin", "HEAD")
            report = work / "site/reports/benchmark-sqlite/run.campaign.json"
            report.parent.mkdir(parents=True)
            report.write_text("{}")
            git("add", str(report.relative_to(work)))
            git("commit", "-m", "evidence")
            with patch.object(module, "ROOT", work):
                with self.assertRaisesRegex(RuntimeError, "not been pushed"):
                    module.require_committed_reports()
                git("push")
                module.require_committed_reports()

    def test_uncommitted_reports_block_next_campaign(self):
        module = load("evidence", ROOT / "scripts/benchmark/evidence.py")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "-q", str(root)], check=True)
            report = root / "site/reports/benchmark-sqlite/run.campaign.json"
            report.parent.mkdir(parents=True)
            report.write_text("{}")
            with patch.object(module, "ROOT", root):
                with self.assertRaisesRegex(RuntimeError, "uncommitted"):
                    module.require_committed_reports()


if __name__ == "__main__":
    unittest.main()
