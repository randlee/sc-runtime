#!/usr/bin/env python3
"""Run release.yml's publish plan and Python version sync without publishing."""

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / ".github/scripts/release_artifacts.py"
MANIFEST = ROOT / "release/publish-artifacts.toml"


def run(*args: str) -> str:
    return subprocess.run(
        [sys.executable, str(TOOL), *args],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    ).stdout


def publishable_members(root: Path) -> set[str]:
    """Names of workspace members whose Cargo.toml does not set publish=false."""
    workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    names = set()
    for pattern in workspace["workspace"]["members"]:
        for member in root.glob(pattern):
            crate = tomllib.loads((member / "Cargo.toml").read_text(encoding="utf-8"))
            if crate["package"].get("publish", True) is not False:
                names.add(crate["package"]["name"])
    return names


def compare_publish_plan(root: Path, planned: list[str]) -> list[str]:
    """The publish plan must equal the publishable workspace members exactly."""
    members = publishable_members(root)
    if members == set(planned):
        return []
    return [
        "publish plan differs from the publishable workspace crates\n"
        f"  workspace: {', '.join(sorted(members))}\n"
        f"  publish plan: {', '.join(sorted(planned))}"
    ]


def check_publish_plan() -> list[str]:
    plan = run("list-publish-plan", "--manifest", str(MANIFEST))
    return compare_publish_plan(ROOT, [row.split("|")[0] for row in plan.splitlines()])


def check_python_version_sync() -> list[str]:
    manifest = tomllib.loads(MANIFEST.read_text(encoding="utf-8"))
    failures = []
    for distribution in manifest.get("python_distributions", []):
        source = ROOT / distribution["source"] / "pyproject.toml"
        with tempfile.TemporaryDirectory() as temporary:
            copy = Path(temporary) / "pyproject.toml"
            shutil.copyfile(source, copy)
            try:
                run(
                    "sync-python-version",
                    "--workspace-toml",
                    "Cargo.toml",
                    "--pyproject",
                    str(copy),
                )
            except subprocess.CalledProcessError as error:
                failures.append(f"{source.relative_to(ROOT)}: {error.stderr.strip()}")
    return failures


def main() -> int:
    failures = check_publish_plan() + check_python_version_sync()
    for failure in failures:
        print(failure, file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
