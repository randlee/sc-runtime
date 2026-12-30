"""Regressions for in-place composition and bounded tbls downloads."""

import contextlib
import hashlib
import importlib.util
import io
import json
import os
import runpy
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "tooling_driver", ROOT / "scripts/new_project.py"
)
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)


class ComposeVersionTests(unittest.TestCase):
    def test_wrapper_rejects_versions_below_floor_and_accepts_newer(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / "sc-compose"
            environment = dict(
                os.environ, PATH=f"{temporary}{os.pathsep}{os.environ.get('PATH', '')}"
            )
            for version, accepted in (
                ("1.9.0", False),
                ("1.10.1-rc1", False),
                ("1.11.0-rc1", False),
                ("1.10.1", False),
                ("1.11.0", True),
                ("2.0.0", True),
            ):
                with self.subTest(version=version):
                    binary.write_text(f"#!/bin/sh\nprintf 'sc-compose {version}\\n'\n")
                    binary.chmod(0o755)
                    result = subprocess.run(
                        [
                            "bash",
                            str(ROOT / "scripts/with_sc_compose.sh"),
                            sys.executable,
                            "-c",
                            "print('ran')",
                        ],
                        env=environment,
                        capture_output=True,
                        text=True,
                        timeout=30,
                        check=False,
                    )
                    self.assertEqual(
                        result.returncode, 0 if accepted else 1, result.stderr
                    )
                    self.assertEqual(result.stdout.strip(), "ran" if accepted else "")
                    if not accepted:
                        self.assertIn(
                            "sc-compose 1.11.0 or newer is required", result.stderr
                        )


class RenderDocumentsTests(unittest.TestCase):
    def test_package_is_rendered_once_and_retained_in_place(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "ui").mkdir()
            for name in driver.COMPOSE_DOCS:
                (root / name).write_text("Project guide\n")
            package = root / "ui/package.json"
            package.write_text('{"selected": {{ mcp_app | tojson }}}')
            answers = root / "answers.json"
            answers.write_text(json.dumps({"ui": "web", "mcp_app": True}))
            with patch.object(
                driver, "run_command", wraps=driver.run_command
            ) as commands:
                driver.render_documents(root, driver.locate_sc_compose(), answers)
            self.assertEqual(len(commands.call_args_list), 3)
            self.assertEqual(json.loads(package.read_text()), {"selected": True})
            for name in driver.COMPOSE_DOCS:
                self.assertFalse((root / name).exists())
                self.assertTrue((root / name.removesuffix(".j2")).is_file())


class TblsInstallerTests(unittest.TestCase):
    def test_checksum_is_checked_before_installing_the_downloaded_binary(self):
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as bundle:
            bundle.writestr("tbls", b"downloaded tbls binary")
        payload = archive.getvalue()
        digest = hashlib.sha256(payload).hexdigest()
        for checksum in (digest, "0" * 64):
            with (
                self.subTest(checksum=checksum),
                tempfile.TemporaryDirectory() as temporary,
            ):
                root = Path(temporary)
                (root / "tools").mkdir()
                (root / "tools/tbls.toml").write_text(
                    f'version = "fixture"\n[sha256]\ndarwin_arm64 = "{checksum}"\n'
                )
                with (
                    contextlib.chdir(root),
                    patch("platform.system", return_value="Darwin"),
                    patch("platform.machine", return_value="arm64"),
                    patch(
                        "urllib.request.urlopen", return_value=io.BytesIO(payload)
                    ) as download,
                ):
                    if checksum == digest:
                        runpy.run_path(str(ROOT / "template/tools/tbls-install.py"))
                        self.assertEqual(
                            (root / "tools/bin/tbls").read_bytes(),
                            b"downloaded tbls binary",
                        )
                    else:
                        with self.assertRaisesRegex(
                            SystemExit, "TBLS.CHECKSUM_MISMATCH"
                        ):
                            runpy.run_path(str(ROOT / "template/tools/tbls-install.py"))
                        self.assertFalse((root / "tools/bin/tbls").exists())
                    self.assertGreater(download.call_args.kwargs["timeout"], 0)


if __name__ == "__main__":
    unittest.main()
