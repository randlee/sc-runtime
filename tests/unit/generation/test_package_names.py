"""Every rendered crate directory has a matching project-prefixed package."""

import json
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts import new_project as driver
from tests.integration.generation.generate_owned import cargo_generate


ROOT = Path(__file__).resolve().parents[3]


class PackageNameTests(unittest.TestCase):
    def test_package_names_and_metadata_for_every_fixture(self):
        schema = driver.load_schema(ROOT)
        for fixture in sorted((ROOT / "wizard/fixtures").glob("*.json")):
            with (
                self.subTest(fixture=fixture.name),
                tempfile.TemporaryDirectory() as tmp,
            ):
                answers = driver.validate(schema, json.loads(fixture.read_text()))
                values = driver.write_values(answers)
                project = answers["project_name"]
                dest = Path(tmp) / project
                try:
                    cargo_generate(ROOT, dest, project, values)
                    driver.apply_checkout_patch(dest, ROOT)
                finally:
                    values.unlink()
                for manifest in (dest / "crates").glob("*/Cargo.toml"):
                    data = tomllib.loads(manifest.read_text())
                    self.assertEqual(
                        data["package"]["name"], f"{project}-{manifest.parent.name}"
                    )
                result = subprocess.run(
                    ["cargo", "metadata", "--format-version", "1", "--no-deps"],
                    cwd=dest,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
