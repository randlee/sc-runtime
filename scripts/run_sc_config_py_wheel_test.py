#!/usr/bin/env python3
"""`just test sc-config-py-wheel`: build both sc-config wheels, then check them.

Builds the production wheel and the `test-hooks` wheel of `crates/sc-config-py`
with maturin, then runs `crates/sc-config-py/tests/run_wheel_checks.py`, which
installs them in a fresh PyYAML-free venv and runs the production check,
pyright and the Python tests.

Everything is written under `target/sc-config-py-wheel/`, emptied first:
`dist/` (production wheel), `test-dist/` (test-hooks wheel, never shipped) and
`venv/`.

Optional environment, set by CI for each matrix entry:

- `SC_CONFIG_PY_TARGET`: Rust target triple. Default: the host.
- `SC_CONFIG_PY_MANYLINUX`: a manylinux version such as `2_28`; builds with
  `--compatibility manylinux_2_28 --zig` (needs `maturin[zig]`).
- `SC_CONFIG_PY_PLATFORM`: the wheel platform tag both wheels must carry.
  Default: the tag of the production wheel just built.

Needs maturin 1.14.1 or newer, as `python -m maturin` or on PATH.
"""

import importlib.util
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
CRATE = REPO_ROOT / "crates" / "sc-config-py"
OUTPUT = REPO_ROOT / "target" / "sc-config-py-wheel"
# Failure guards for a command tree that stops making progress, not timing
# assertions: a cold release build takes minutes, the checks well under one.
BUILD_TIMEOUT = 3600
CHECK_TIMEOUT = 1800


class WheelTestError(Exception):
    """A setup or build fault with a message that says what to do."""


def load_owned_process():
    path = REPO_ROOT / "tests" / "integration" / "generation" / "owned_process.py"
    spec = importlib.util.spec_from_file_location("sc_config_py_owned_process", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def maturin_command(find_spec=importlib.util.find_spec, which=shutil.which):
    """The maturin of this interpreter when it has one, else the one on PATH."""
    if find_spec("maturin") is not None:
        return [sys.executable, "-m", "maturin"]
    found = which("maturin")
    if found is None:
        raise WheelTestError(
            "WHEEL.TOOL_MISSING maturin is not installed — pip install maturin==1.14.1 "
            "(maturin[zig]==1.14.1 when SC_CONFIG_PY_MANYLINUX is set); no wheel is built"
        )
    return [found]


def build_command(maturin, out, environ, *, hooks):
    """The maturin build of one wheel, from the optional `SC_CONFIG_PY_*` settings."""
    command = [
        *maturin, "build", "--release", "--locked",
        "--manifest-path", str(CRATE / "Cargo.toml"),
        "--out", str(out), "--interpreter", sys.executable,
    ]
    target = environ.get("SC_CONFIG_PY_TARGET")
    if target:
        command += ["--target", target]
    manylinux = environ.get("SC_CONFIG_PY_MANYLINUX")
    if manylinux:
        command += ["--compatibility", f"manylinux_{manylinux}", "--zig"]
    if hooks:
        command += ["--features", "test-hooks"]
    return command


def built_platform(directory):
    """The first platform tag of the one wheel in `directory`."""
    wheels = sorted(Path(directory).glob("sc_config-*.whl"))
    if len(wheels) != 1:
        raise WheelTestError(
            f"WHEEL.BUILD_OUTPUT expected one sc_config wheel in {directory}, found "
            f"{[wheel.name for wheel in wheels]} — read the maturin output above"
        )
    return wheels[0].name.removesuffix(".whl").rsplit("-", 1)[-1].split(".")[0]


def check_command(dist, test_dist, venv, platform):
    return [
        sys.executable, str(CRATE / "tests" / "run_wheel_checks.py"),
        "--production", str(dist), "--hooks", str(test_dist),
        "--platform", platform, "--venv", str(venv),
    ]


def main(environ=None):
    environ = os.environ if environ is None else environ
    owned = load_owned_process()
    dist, test_dist, venv = OUTPUT / "dist", OUTPUT / "test-dist", OUTPUT / "venv"
    try:
        maturin = maturin_command()
        if OUTPUT.exists():
            shutil.rmtree(OUTPUT)
        for out, hooks in ((dist, False), (test_dist, True)):
            owned.run(
                build_command(maturin, out, environ, hooks=hooks), timeout=BUILD_TIMEOUT,
                cwd=REPO_ROOT, stdin=subprocess.DEVNULL, check=True,
            )
        platform = environ.get("SC_CONFIG_PY_PLATFORM") or built_platform(dist)
        owned.run(
            check_command(dist, test_dist, venv, platform), timeout=CHECK_TIMEOUT,
            cwd=REPO_ROOT, stdin=subprocess.DEVNULL, check=True,
        )
    except WheelTestError as error:
        print(error, file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as error:
        print(f"WHEEL.STEP_FAILED exit {error.returncode}: {' '.join(map(str, error.cmd))}", file=sys.stderr)
        return 1
    except subprocess.TimeoutExpired as error:
        print(f"WHEEL.STEP_TIMEOUT after {error.timeout}s: {' '.join(map(str, error.cmd))}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
