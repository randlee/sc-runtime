"""Install and test real production/test wheels in one isolated, PyYAML-free venv."""
import argparse
import importlib.util
from pathlib import Path
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = ROOT.parents[1]
_spec = importlib.util.spec_from_file_location(
    "sc_config_py_owned_commands", REPO_ROOT / "tests/integration/generation/owned_process.py")
_owned = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_owned)

_budget_spec = importlib.util.spec_from_file_location(
    "sc_config_py_wheel_budget", REPO_ROOT / "scripts/sc_config_py_wheel_budget.py")
_budget = importlib.util.module_from_spec(_budget_spec)
_budget_spec.loader.exec_module(_budget)
VENV_TIMEOUT = _budget.VENV_SECONDS
INSTALL_TIMEOUT = _budget.INSTALL_SECONDS
CHECK_TIMEOUT = _budget.CHECK_CHILD_SECONDS


def show_output(stdout, stderr):
    for stream, data in ((sys.stdout, stdout), (sys.stderr, stderr)):
        if data:
            stream.write(data.decode(errors="replace") if isinstance(data, bytes) else data)
            stream.flush()


def run(*args, timeout):
    """Bound one command tree and retain diagnostics on failure or expiry."""
    command = [str(arg) for arg in args]
    try:
        result = _owned.run(command, timeout=timeout, stdin=subprocess.DEVNULL,
                            capture_output=True, text=True)
    except subprocess.TimeoutExpired as error:
        show_output(error.stdout, error.stderr)
        raise
    show_output(result.stdout, result.stderr)
    result.check_returncode()
    return result


def wheel(directory, platform):
    files = list(Path(directory).glob("sc_config-*.whl"))
    if len(files) != 1:
        raise RuntimeError(f"expected one sc_config wheel in {directory}, found {files}")
    path = files[0].resolve()
    interpreter, abi, platforms = path.name.rsplit("-", 3)[-3:]
    if interpreter != "cp311" or abi != "abi3" or platform not in platforms.removesuffix(".whl").split("."):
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
    parser.add_argument("--hooks", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--venv", required=True)
    args = parser.parse_args(argv)
    production = wheel(args.production, args.platform)
    hooks = wheel(args.hooks, args.platform)
    environment = Path(args.venv).resolve()
    run(sys.executable, "-m", "venv", environment, timeout=VENV_TIMEOUT)
    python = environment / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    run(python, "-m", "pip", "install", "--no-index", "--no-deps", production, timeout=INSTALL_TIMEOUT)
    run(python, ROOT / "tests/check_production.py", timeout=CHECK_TIMEOUT)
    run(python, "-m", "pip", "install", "pyright==1.1.407", timeout=INSTALL_TIMEOUT)
    # Pyright's strict mode is a project setting, not a --strict CLI option.
    run(python, "-m", "pyright", "--pythonpath", python, "--project", ROOT / "pyrightconfig.json", timeout=CHECK_TIMEOUT)
    run(python, "-m", "pip", "install", "--no-index", "--no-deps", "--force-reinstall", hooks, timeout=INSTALL_TIMEOUT)
    run(python, "-m", "unittest", "discover", "-s", ROOT / "tests", timeout=CHECK_TIMEOUT)


if __name__ == "__main__":
    main()
