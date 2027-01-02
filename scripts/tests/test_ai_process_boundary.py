"""The AI process boundary rejects the named symbols, including split paths."""

import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "ai_boundary", Path(__file__).resolve().parents[1] / "check_ai_process_boundary.py"
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class AiProcessBoundaryTests(unittest.TestCase):
    def test_forbidden_symbols_and_safe_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "lib.rs"
            source.write_text("fn run() { session.send_line(message); }")
            self.assertEqual(module.violations(root), [])
            for symbol in (
                "tokio::process",
                "std::process",
                "Command::new",
                "tokio ::\nprocess",
            ):
                with self.subTest(symbol=symbol):
                    source.write_text(symbol)
                    self.assertEqual(len(module.violations(root)), 1)


if __name__ == "__main__":
    unittest.main()
