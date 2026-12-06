"""Prerelease wheel verification must compare versions exactly."""

import contextlib
import io
import json
import shlex
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


class PrereleaseConfigTests(unittest.TestCase):
    def test_installed_version_must_equal_requested_version(self):
        config = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )
        command = (
            config["prerelease"]["verify"]
            .replace("{python}", "python")
            .replace("{version}", "1.2.3")
        )
        script = shlex.split(command)[2]
        for installed, expected in (("1.2.3", 0), ("1.2.30", 1)):
            with (
                self.subTest(installed=installed),
                patch("importlib.metadata.version", return_value=installed),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                with self.assertRaises(SystemExit) as result:
                    exec(script, {})
                self.assertEqual(result.exception.code, expected)


if __name__ == "__main__":
    unittest.main()
