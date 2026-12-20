"""Exercise the real type-check script with a controlled, offline generator."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "template/ui/scripts/check-types.mjs"


class CheckTypesTests(unittest.TestCase):
    def test_missing_generator_fails_and_cleans_up(self):
        node = shutil.which("node")
        self.assertIsNotNone(node, "node is required")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = dict(os.environ, PATH=str(root), TMPDIR=str(root))
            env.pop("npm_execpath", None)
            result = subprocess.run(
                [node, str(SCRIPT)], cwd=root, env=env, text=True, capture_output=True
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("API types generator failed", result.stderr)
            self.assertIn("ENOENT", result.stderr)
            self.assertEqual(list(root.glob("ui-types-*")), [])

    def test_comparison_generator_failures_and_cleanup(self):
        node = shutil.which("node")
        self.assertIsNotNone(node, "node is required")
        for generated, committed, status, expected, message in (
            ("same\n", "same\n", 0, 0, ""),
            ("new\n", "old\n", 0, 1, "Generated API types are stale"),
            ("", "old\n", 7, 7, "API types generator failed"),
        ):
            with (
                self.subTest(status=status, expected=expected),
                tempfile.TemporaryDirectory() as temporary,
            ):
                root = Path(temporary)
                bin_dir = root / "bin"
                bin_dir.mkdir()
                npm = bin_dir / "npm"
                npm.write_text(
                    '#!/bin/sh\nif [ "$FAKE_STATUS" != 0 ]; then exit "$FAKE_STATUS"; fi\nfor arg do :; done\nexec /bin/cp "$FAKE_TYPES" "$arg"\n'
                )
                npm.chmod(0o755)
                expected_file = root / "generated"
                expected_file.write_text(generated)
                actual_file = root / "committed"
                actual_file.write_text(committed)
                env = dict(
                    os.environ,
                    PATH=str(bin_dir),
                    TMPDIR=str(root),
                    FAKE_STATUS=str(status),
                    FAKE_TYPES=str(expected_file),
                    SC_UI_TYPES_FILE=str(actual_file),
                )
                env.pop("npm_execpath", None)
                result = subprocess.run(
                    [node, str(SCRIPT)],
                    cwd=root,
                    env=env,
                    text=True,
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(result.returncode, expected, result.stderr)
                self.assertIn(message, result.stderr)
                if not message:
                    self.assertEqual(result.stderr, "")
                self.assertEqual(list(root.glob("ui-types-*")), [])

    def test_missing_committed_file_fails_and_cleans_up(self):
        node = shutil.which("node")
        self.assertIsNotNone(node, "node is required")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            npm = root / "npm"
            npm.write_text('#!/bin/sh\nfor arg do :; done\nprintf generated > "$arg"\n')
            npm.chmod(0o755)
            env = dict(
                os.environ,
                PATH=str(root),
                TMPDIR=str(root),
                SC_UI_TYPES_FILE=str(root / "missing"),
            )
            env.pop("npm_execpath", None)
            result = subprocess.run(
                [node, str(SCRIPT)],
                cwd=root,
                env=env,
                text=True,
                capture_output=True,
                check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("ENOENT", result.stderr)
            self.assertEqual(list(root.glob("ui-types-*")), [])

    def test_npm_execpath_runs_through_node(self):
        node = shutil.which("node")
        self.assertIsNotNone(node, "node is required")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fake_cli = root / "npm-cli.js"
            fake_cli.write_text(
                "require('node:fs').writeFileSync(process.argv.at(-1), 'same')"
            )
            committed = root / "committed"
            committed.write_text("same")
            env = dict(
                os.environ,
                PATH=str(root),
                TMPDIR=str(root),
                npm_execpath=str(fake_cli),
                SC_UI_TYPES_FILE=str(committed),
            )
            result = subprocess.run(
                [node, str(SCRIPT)],
                cwd=root,
                env=env,
                text=True,
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(list(root.glob("ui-types-*")), [])


if __name__ == "__main__":
    unittest.main()
