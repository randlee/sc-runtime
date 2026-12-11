"""Install and test the production wheel in one isolated, PyYAML-free venv."""

import argparse
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = ROOT.parents[1]
_spec = importlib.util.spec_from_file_location(
    "sc_config_py_owned_commands",
    REPO_ROOT / "tests/integration/generation/owned_process.py",
)
_owned = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_owned)


def show_output(stdout, stderr):
    for stream, data in ((sys.stdout, stdout), (sys.stderr, stderr)):
        if data:
            stream.write(
                data.decode(errors="replace") if isinstance(data, bytes) else data
            )
            stream.flush()


def run(*args, timeout, env=None):
    """Bound one command tree and retain diagnostics on failure or expiry."""
    command = [str(arg) for arg in args]
    try:
        result = _owned.run(
            command,
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            env=env,
        )
    except subprocess.TimeoutExpired as error:
        show_output(error.stdout, error.stderr)
        raise
    show_output(result.stdout, result.stderr)
    result.check_returncode()
    return result


def compiler_environment():
    """Keep test isolation plus the Windows compiler/SDK discovery settings."""
    names = {
        "include",
        "lib",
        "libpath",
        "programfiles",
        "programfiles(x86)",
        "programw6432",
        "vsinstalldir",
        "vcinstalldir",
        "vctoolsinstalldir",
        "vctoolsversion",
        "windowssdkdir",
        "windowssdkversion",
        "windowssdkbinpath",
        "windowssdkverbinpath",
        "universalcrtsdkdir",
        "ucrtversion",
        "vscmd_arg_tgt_arch",
        "vscmd_arg_host_arch",
        "vs160comntools",
        "vs170comntools",
    }
    return {
        **_owned.tool_environment(),
        **{key: value for key, value in os.environ.items() if key.lower() in names},
    }


def _provision_pyright(python):
    """Fetch the declared tools and initialize Node before guarded checks."""
    for command in (
        [
            python,
            "-m",
            "pip",
            "install",
            "--require-hashes",
            "-r",
            ROOT / "tests/pyright-requirements.txt",
        ],
        [python, "-m", "pyright", "--version"],
    ):
        run(*command, timeout=_owned.FAILURE_GUARD, env=_pyright_environment())


def _pyright_environment():
    return {
        **os.environ,
        "PYRIGHT_PYTHON_FORCE_VERSION": "1.1.407",
        "PYRIGHT_PYTHON_USE_BUNDLED_PYRIGHT": "1",
    }


def wheel(directory, platform):
    files = list(Path(directory).glob("sc_config_py-*.whl"))
    if len(files) != 1:
        raise RuntimeError(
            f"expected one sc_config wheel in {directory}, found {files}"
        )
    path = files[0].resolve()
    interpreter, abi, platforms = path.name.rsplit("-", 3)[-3:]
    if (
        interpreter != "cp311"
        or abi != "abi3"
        or platform not in platforms.removesuffix(".whl").split(".")
    ):
        raise RuntimeError(f"incorrect wheel tags: {path.name}")
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if not any(name.endswith("/py.typed") for name in names):
            raise RuntimeError("wheel is missing py.typed")
        if not any(name.endswith(".pyi") for name in names):
            raise RuntimeError("wheel is missing its type stub")
    return path


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--production", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--venv", required=True)
    args = parser.parse_args(argv)
    production = wheel(args.production, args.platform)
    environment = Path(args.venv).resolve()
    run(
        sys.executable,
        "-m",
        "venv",
        environment,
        timeout=_owned.FAILURE_GUARD,
        env=dict(os.environ),
    )
    python = environment / (
        "Scripts/python.exe" if sys.platform == "win32" else "bin/python"
    )
    run(
        python,
        "-m",
        "pip",
        "install",
        "--no-index",
        "--no-deps",
        production,
        timeout=_owned.FAILURE_GUARD,
        env=dict(os.environ),
    )
    _provision_pyright(python)
    # Pyright's strict mode is a project setting, not a --strict CLI option.
    # JSON output also prevents the wrapper's optional online version check.
    run(
        python,
        "-m",
        "pyright",
        "--outputjson",
        "--pythonpath",
        python,
        "--project",
        ROOT / "pyrightconfig.json",
        timeout=_owned.FAILURE_GUARD,
        env=_pyright_environment(),
    )
    run(
        python,
        "-m",
        "pytest",
        "-q",
        ROOT / "tests",
        timeout=_owned.FAILURE_GUARD,
        env=compiler_environment(),
    )


if __name__ == "__main__":
    main()
