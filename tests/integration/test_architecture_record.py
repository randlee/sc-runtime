from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[2]


class ArchitectureRecordTests(unittest.TestCase):
    def test_architecture_lists_adr_run_0305_once(self):
        path = ROOT / "docs/architecture.md"
        text = path.read_text(encoding="utf-8")
        headings = [
            line
            for line in text.splitlines()
            if line.startswith("## ADR-RUN-0305:")
        ]
        self.assertEqual(len(headings), 1)


if __name__ == "__main__":
    unittest.main()
