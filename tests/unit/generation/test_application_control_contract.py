"""The public custom-provider context works without a framework worker."""
import os
import subprocess
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tests/integration/generation"))
from owned_process import run


def guarded(args, **kwargs):
    try:
        return run(args, timeout=300, stdin=subprocess.DEVNULL,
                   text=True, capture_output=True, **kwargs)
    except subprocess.TimeoutExpired as error:
        raise AssertionError(f"HANG in {args!r}; stdout: {error.stdout!r}; stderr: {error.stderr!r}") from error


class ApplicationControlContract(unittest.TestCase):
    def test_ordinary_feature_consumer(self):
        # This separate workspace never enables sc-cron's test-utils dev edge.
        manifest = ROOT / "tests/contracts/phase-c/application-control/Cargo.toml"
        with tempfile.TemporaryDirectory(prefix="application-control-target-") as target:
            env = dict(os.environ, CARGO_BUILD_JOBS="2", CARGO_TARGET_DIR=target)
            build = guarded(
                ["cargo", "build", "--locked", "--manifest-path", str(manifest)],
                cwd=ROOT, env=env,
            )
            self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
            executable = Path(target) / "debug" / ("application-control-contract.exe" if os.name == "nt" else "application-control-contract")
            result = guarded([str(executable)], cwd=ROOT, env=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("ordinary application-owned context contract passed", result.stdout)
