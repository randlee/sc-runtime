"""Install and test real production/test wheels in one isolated, PyYAML-free venv."""
import argparse
from pathlib import Path
import subprocess
import sys
import venv
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def run(*args):
    subprocess.run([str(arg) for arg in args], check=True)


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--production", required=True)
    parser.add_argument("--hooks", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--venv", required=True)
    args = parser.parse_args()
    production = wheel(args.production, args.platform)
    hooks = wheel(args.hooks, args.platform)
    environment = Path(args.venv).resolve()
    venv.EnvBuilder(with_pip=True).create(environment)
    python = environment / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    run(python, "-m", "pip", "install", "--no-index", "--no-deps", production)
    run(python, ROOT / "tests/check_production.py")
    run(python, "-m", "pip", "install", "pyright==1.1.407")
    # Pyright's strict mode is a project setting, not a --strict CLI option.
    run(python, "-m", "pyright", "--pythonpath", python, "--project", ROOT / "pyrightconfig.json")
    run(python, "-m", "pip", "install", "--no-index", "--no-deps", "--force-reinstall", hooks)
    run(python, "-m", "unittest", "discover", "-s", ROOT / "tests")


if __name__ == "__main__":
    main()
