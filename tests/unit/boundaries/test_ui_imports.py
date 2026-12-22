"""Shared screens depend only on the AppClient port."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def valid_imports(source):
    if re.search(r"\bisTauri\b", source):
        return False
    clauses = re.findall(
        r"import\s+([^;]*?)\s+from\s*(['\"])@synaptic-canvas/runtime-ui\2\s*;?", source
    )
    references = re.findall(r"\bfrom\s*['\"]@synaptic-canvas/runtime-ui['\"]", source)
    if not clauses or len(clauses) != len(references):
        return False
    for clause, _ in clauses:
        match = re.fullmatch(r"\s*(?:type\s+)?\{([\s\S]*)\}\s*", clause)
        if not match:
            return False
        names = [
            re.split(r"\s+as\s+", re.sub(r"^type\s+", "", item.strip()))[0]
            for item in match.group(1).split(",")
            if item.strip()
        ]
        if not names or any(name != "AppClient" for name in names):
            return False
    return True


class UiImportsTests(unittest.TestCase):
    def test_shared_screens_use_only_app_client(self):
        for path in sorted((ROOT / "template/ui/src").glob("*.vue")):
            with self.subTest(path=path.name):
                self.assertTrue(valid_imports(path.read_text()), path)

    def test_rejects_shell_detection_and_other_imports(self):
        valid = "import type { AppClient } from '@synaptic-canvas/runtime-ui';"
        self.assertTrue(valid_imports(valid))
        for source in (
            valid + " isTauri()",
            "import { Host } from '@synaptic-canvas/runtime-ui';",
            "import client from '@synaptic-canvas/runtime-ui';",
        ):
            with self.subTest(source=source):
                self.assertFalse(valid_imports(source))
