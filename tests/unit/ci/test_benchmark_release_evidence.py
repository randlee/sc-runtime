"""Checks for the release-evidence entry point; tag semantics have their own tests."""

import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "release_evidence", ROOT / "scripts/benchmark/check_release_evidence.py"
)
evidence = importlib.util.module_from_spec(spec)
spec.loader.exec_module(evidence)


class ReleaseEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        subprocess.run(
            ["git", "config", "user.name", "Test"], cwd=self.root, check=True
        )
        subprocess.run(
            ["git", "config", "user.email", "test@example.com"],
            cwd=self.root,
            check=True,
        )
        scripts = self.root / "scripts"
        scripts.mkdir()
        self.verifier = scripts / "check_benchmark_tag.py"
        self.verifier.write_text(
            'def check(root):\n    return "verified " + root.name\n'
        )
        subprocess.run(["git", "add", "scripts"], cwd=self.root, check=True)
        subprocess.run(["git", "commit", "-qm", "fixture"], cwd=self.root, check=True)

    def test_delegates_to_tag_gate(self):
        self.assertEqual(evidence.verify(self.root), "verified " + self.root.name)

    def test_refuses_dirty_tracked_source(self):
        self.verifier.write_text("changed\n")
        with self.assertRaisesRegex(ValueError, "working tree"):
            evidence.verify(self.root)

    def test_propagates_gate_failure(self):
        self.verifier.write_text(
            'def check(root):\n    raise ValueError("missing benchmark")\n'
        )
        subprocess.run(["git", "add", "scripts"], cwd=self.root, check=True)
        subprocess.run(
            ["git", "commit", "-qm", "failing gate"], cwd=self.root, check=True
        )
        with self.assertRaisesRegex(ValueError, "missing benchmark"):
            evidence.verify(self.root)


if __name__ == "__main__":
    unittest.main()
