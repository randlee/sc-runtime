"""Additional runtime scope never bypasses the every-PR template fixture matrix."""

import importlib.util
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

    def test_template_fixture_matrix_runs_for_documentation_only_prs(self):
        workflow = (ROOT / ".github/workflows/template.yml").read_text()
        generate = workflow.split("\n  generate:\n", 1)[1].split(
            "\n  plain-cargo-generate:\n", 1
        )[0]
        self.assertIn("needs: fixtures", generate)
        self.assertNotIn("ci-scope", generate)
        self.assertNotIn("Documentation-only runtime skip", generate)
        conditions = [
            line.strip()
            for line in generate.splitlines()
            if line.strip().startswith("if:")
            # The trailing sccache stats step is diagnostics only and gates
            # nothing. The remaining conditions select fixtures, not PR scope.
            and line.strip() != "if: always()"
        ]
        self.assertEqual(
            conditions,
            [
                "if: contains(matrix.fixture, 'ui')",
                "if: contains(matrix.fixture, 'ui')",
                "if: contains(matrix.fixture, 'ui-desktop')",
                "if: contains(matrix.fixture, 'ui')",
                "if: contains(matrix.fixture, 'ui')",
                "if: contains(matrix.fixture, 'ui')",
                "if: contains(matrix.fixture, 'ui-desktop')",
                "if: ${{ matrix.fixture == 'sqlite-mcp.json' }}",
            ],
        )
        for step in ("Install native desktop dependencies", "Native desktop smoke"):
            self.assertIn(
                f"- name: {step}\n        if: contains(matrix.fixture, 'ui-desktop')",
                generate,
            )
        self.assertEqual(generate.count("if: always()"), 1)
        self.assertIn("- name: sccache stats\n        if: always()", generate)
        for step in ("Checkout", "Generate", "Consumer recipes", "Workspace check"):
            self.assertIn(f"- name: {step}\n", generate)
        for recipe in ("setup", "lint", "test", "build-cli", "build-daemon"):
            self.assertIn(f"just {recipe}", generate)

    def test_empty_path_does_not_require_runtime(self):
        self.assertFalse(ci_scope.requires_runtime(["", "docs/architecture.md"]))
