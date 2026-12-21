"""CI scope keeps documentation-only changes fast without skipping runtime changes."""

import importlib.util
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def load_ci_scope():
    spec = importlib.util.spec_from_file_location(
        "ci_scope", ROOT / ".github" / "scripts" / "ci_scope.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


ci_scope = load_ci_scope()


class CiScopeTests(unittest.TestCase):
    def test_docs_only_change_skips_runtime(self):
        self.assertFalse(
            ci_scope.requires_runtime(
                [
                    "docs/requirements.md",
                    "docs/plans/phase-b/anchors.md",
                    "README.md",
                ]
            )
        )

    def test_crate_template_and_workflow_changes_require_runtime(self):
        self.assertTrue(ci_scope.requires_runtime(["crates/sc-runtime/src/lib.rs"]))
        self.assertTrue(
            ci_scope.requires_runtime(["crates/sc-command/src/observability.rs"])
        )
        self.assertTrue(ci_scope.requires_runtime(["template/Justfile"]))
        self.assertTrue(ci_scope.requires_runtime([".github/workflows/crates.yml"]))
        self.assertTrue(ci_scope.requires_runtime(["Cargo.lock"]))
        self.assertTrue(
            ci_scope.requires_runtime(["packages/sc-runtime-ui/src/index.ts"])
        )
        self.assertTrue(
            ci_scope.requires_runtime(["tools/sqlite-copy-check/src/main.rs"])
        )
        self.assertTrue(ci_scope.requires_runtime([".just/run_lint.py"]))

    def test_template_fixture_matrix_respects_documentation_scope(self):
        workflow = (ROOT / ".github/workflows/template.yml").read_text()
        fixtures = workflow.split("\n  fixtures:\n", 1)[1].split("\n  generate:\n", 1)[
            0
        ]
        generate = workflow.split("\n  generate:\n", 1)[1].split(
            "\n  plain-cargo-generate:\n", 1
        )[0]
        self.assertIn("needs: ci-scope", fixtures)
        self.assertIn("needs: [ci-scope, fixtures]", generate)
        for job in (fixtures, generate):
            self.assertIn("if: ${{ needs.ci-scope.outputs.runtime == 'true' }}", job)
        # The gate uses the classifier's real output for both paths.
        self.assertFalse(ci_scope.requires_runtime(["docs/guide.md"]))
        self.assertTrue(ci_scope.requires_runtime(["crates/sc-runtime/src/lib.rs"]))
        for step in ("Checkout", "Generate", "Consumer recipes", "Workspace check"):
            self.assertIn(f"- name: {step}\n", generate)
        for recipe in ("setup", "lint", "test", "build-cli", "build-daemon"):
            self.assertIn(f"just {recipe}", generate)

    def test_job_scope_outputs_from_actual_git_diffs(self):
        script = ROOT / ".github/scripts/ci_scope.py"
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)

            def git(*args):
                return subprocess.run(
                    ["git", *args], cwd=repo, check=True, capture_output=True, text=True
                ).stdout.strip()

            git("init", "-q")
            git(
                "-c",
                "user.name=CI Test",
                "-c",
                "user.email=ci@example.test",
                "commit",
                "--allow-empty",
                "-qm",
                "base",
            )
            base = git("rev-parse", "HEAD")
            for path, expected in (
                (
                    "docs/guide.md",
                    {"runtime": "false", "sc_config": "false", "public_api": "false"},
                ),
                (
                    "crates/sc-config/src/lib.rs",
                    {"runtime": "true", "sc_config": "true", "public_api": "true"},
                ),
            ):
                changed = repo / path
                changed.parent.mkdir(parents=True, exist_ok=True)
                changed.write_text("content\n")
                git("add", path)
                git(
                    "-c",
                    "user.name=CI Test",
                    "-c",
                    "user.email=ci@example.test",
                    "commit",
                    "-qm",
                    path,
                )
                result = subprocess.run(
                    [sys.executable, str(script), base, "HEAD"],
                    cwd=repo,
                    check=True,
                    capture_output=True,
                    text=True,
                ).stdout
                self.assertEqual(
                    dict(line.split("=", 1) for line in result.splitlines()), expected
                )
                base = git("rev-parse", "HEAD")

    def test_heavy_jobs_preserve_names_and_use_scope_gate(self):
        jobs = (
            ("crates.yml", "crates", "runtime", "just lint and just test"),
            ("store-mysql.yml", "live", "runtime", "store-mysql live SQL"),
            ("store-postgres.yml", "live", "runtime", "store-postgres live SQL"),
            (
                "sc-config-py.yml",
                "wheel",
                "sc_config",
                "sc-config ${{ matrix.platform }}",
            ),
            (
                "public-api.yml",
                "public-api",
                "public_api",
                "ADR-RUN-0024 public surface",
            ),
        )
        for filename, job, field, name in jobs:
            with self.subTest(workflow=filename):
                text = (ROOT / ".github/workflows" / filename).read_text()
                section = text.split(f"\n  {job}:\n", 1)[1]
                section = re.split(r"\n  [\w-]+:\s*(?:\n|$)", section, maxsplit=1)[0]
                section = section.split("\n    steps:", 1)[0]
                self.assertIn(f"name: {name}", section)
                self.assertIn("needs: ci-scope", section)
                self.assertIn(f"needs.ci-scope.outputs.{field} == 'true'", section)
        crates = (ROOT / ".github/workflows/crates.yml").read_text()
        self.assertIn("name: Lint documentation diff", crates)
        self.assertIn('git diff --check "$BASE_SHA" "$GITHUB_SHA"', crates)

    def test_empty_path_does_not_require_runtime(self):
        self.assertFalse(ci_scope.requires_runtime(["", "docs/architecture.md"]))
