#!/usr/bin/env python3
"""`just test sc-config-py-wheel`: check checkout and relocated-sdist wheels.

Builds one production variant, installs it in a fresh PyYAML-free venv and
runs the Python tests and strict typing. Also exports an sdist, rebuilds it
outside the checkout, deletes its sources and tests that wheel in another venv.

Each invocation keeps its own `target/sc-config-py-wheel/run-*/` tree with
`dist/`, `venv/`, `sdist/`, `sdist-wheel/` and `sdist-venv/`. The path is
printed for inspection. Extracted sources are temporary.

Optional environment, set by CI for each matrix entry:

- `SC_CONFIG_PY_TARGET`: Rust target triple. Default: the host.
- `SC_CONFIG_PY_MANYLINUX`: a manylinux version such as `2_28`; builds with
  `--compatibility manylinux_2_28 --zig` (needs `maturin[zig]`).
- `SC_CONFIG_PY_PLATFORM`: the platform tag all wheels must carry.
  Default: the tag of the production wheel just built.

Needs maturin 1.14.1 or newer, as `python -m maturin` or on PATH.
"""

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
CRATE = REPO_ROOT / "crates" / "sc-config-py"
OUTPUT = REPO_ROOT / "target" / "sc-config-py-wheel"
# Failure guards for a command tree that stops making progress, not timing
# assertions: a cold release build takes minutes, the checks well under one.
BUILD_TIMEOUT = 3600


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


def build_command(maturin, out, environ, *, relocated=False):
    """The maturin build of one wheel, from the optional `SC_CONFIG_PY_*` settings."""
    command = [*maturin, "build", "--release"]
    if relocated:
        # The exported workspace prunes its lockfile; resolve only cached
        # dependencies, using the exported pyproject's manifest location.
        command += ["--offline"]
    else:
        command += ["--locked", "--manifest-path", str(CRATE / "Cargo.toml")]
    command += ["--out", str(out), "--interpreter", sys.executable]
    target = environ.get("SC_CONFIG_PY_TARGET")
    if target:
        command += ["--target", target]
    manylinux = environ.get("SC_CONFIG_PY_MANYLINUX")
    if manylinux:
        command += ["--compatibility", f"manylinux_{manylinux}", "--zig"]
    return command


def built_wheel(directory):
    """The one wheel in `directory`, with actionable output on a build fault."""
    wheels = sorted(Path(directory).glob("sc_config_py-*.whl"))
    if len(wheels) != 1:
        raise WheelTestError(
            f"WHEEL.BUILD_OUTPUT expected one sc_config wheel in {directory}, found "
            f"{[wheel.name for wheel in wheels]} — read the maturin output above"
        )
    return wheels[0]


def built_platform(directory):
    """The first platform tag of the one wheel in `directory`."""
    return (
        built_wheel(directory)
        .name.removesuffix(".whl")
        .rsplit("-", 1)[-1]
        .split(".")[0]
    )


def rebuild_sdist(owned, maturin, environ, output):
    sdists, wheels = output / "sdist", output / "sdist-wheel"
    owned.run(
        [
            *maturin,
            "sdist",
            "--manifest-path",
            str(CRATE / "Cargo.toml"),
            "--out",
            str(sdists),
        ],
        timeout=BUILD_TIMEOUT,
        cwd=REPO_ROOT,
        stdin=subprocess.DEVNULL,
        check=True,
        env=dict(environ),
    )
    archives = sorted(sdists.glob("sc_config_py-*.tar.gz"))
    if len(archives) != 1:
        raise WheelTestError(
            f"WHEEL.SDIST_OUTPUT expected one sdist in {sdists}, found {archives}"
        )
    with tempfile.TemporaryDirectory(prefix="sc-config-py-sdist-") as temp:
        shutil.unpack_archive(str(archives[0]), temp)
        projects = list(Path(temp).glob("*/pyproject.toml"))
        if len(projects) != 1:
            raise WheelTestError(
                f"WHEEL.SDIST_LAYOUT expected one exported pyproject, found {projects}"
            )
        owned.run(
            build_command(maturin, wheels, environ, relocated=True),
            timeout=BUILD_TIMEOUT,
            cwd=projects[0].parent,
            stdin=subprocess.DEVNULL,
            check=True,
            env=dict(environ),
        )
    return wheels


def load_checks():
    path = CRATE / "tests" / "run_wheel_checks.py"
    spec = importlib.util.spec_from_file_location("sc_config_py_sdist_checks", path)
    checks = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(checks)
    return checks


def check_sdist_wheel(checks, directory, platform, output, reference_writer):
    wheel, venv = built_wheel(directory), output / "sdist-venv"
    checks.run(sys.executable, "-m", "venv", venv, timeout=checks._owned.FAILURE_GUARD)
    python = venv / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    checks.run(
        python,
        "-m",
        "pip",
        "install",
        "--no-index",
        "--no-deps",
        wheel,
        timeout=checks._owned.FAILURE_GUARD,
    )
    checks._provision_pyright(python)
    checks.run(
        python,
        "-m",
        "pytest",
        "-q",
        CRATE / "tests",
        timeout=checks._owned.FAILURE_GUARD,
        env=checks.test_environment(reference_writer),
    )
    checks.wheel(directory, platform)


def check_args(dist, venv, platform):
    return [
        "--production",
        str(dist),
        "--platform",
        platform,
        "--venv",
        str(venv),
    ]


def main(environ=None):
    # Build tools need the complete compiler/SDK environment, unlike test children.
    environ = dict(os.environ if environ is None else environ)
    owned = load_owned_process()
    checks = load_checks()
    try:
        maturin = maturin_command()
        OUTPUT.mkdir(parents=True, exist_ok=True)
        output = Path(tempfile.mkdtemp(prefix="run-", dir=OUTPUT))
        print(f"wheel test output: {output}", flush=True)
        dist, venv = output / "dist", output / "venv"
        owned.run(
            build_command(maturin, dist, environ),
            timeout=BUILD_TIMEOUT,
            cwd=REPO_ROOT,
            stdin=subprocess.DEVNULL,
            check=True,
            env=environ,
        )
        reference_writer = checks.build_reference_writer(environ)
        platform = environ.get("SC_CONFIG_PY_PLATFORM") or built_platform(dist)
        check_sdist_wheel(
            checks,
            rebuild_sdist(owned, maturin, environ, output),
            platform,
            output,
            reference_writer,
        )
        checks.main(
            check_args(dist, venv, platform) + ["--reference-writer", reference_writer]
        )
    except WheelTestError as error:
        print(error, file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as error:
        print(
            f"WHEEL.STEP_FAILED exit {error.returncode}: {' '.join(map(str, error.cmd))}",
            file=sys.stderr,
        )
        return 1
    except subprocess.TimeoutExpired as error:
        print(
            f"WHEEL.STEP_TIMEOUT after {error.timeout}s: {' '.join(map(str, error.cmd))}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
