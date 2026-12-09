#!/usr/bin/env python3
"""Select an unused patch version and push the sc-runtime prerelease tag."""

import argparse
import re
import shlex
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "release/publish-artifacts.toml"
PYPROJECT = ROOT / "crates/sc-config-py/pyproject.toml"


def git(*args):
    result = subprocess.run(
        ["git", *args], cwd=ROOT, check=False, text=True, capture_output=True
    )
    if result.returncode:
        raise ValueError(f"git {' '.join(args)}: {result.stderr.strip()}")
    return result.stdout.strip()


def published(version):
    sys.path.insert(0, str(ROOT / ".github/scripts"))
    from release_manifest import (
        check_version_publication,
        load_manifest,
        registry_version_state,
    )

    unexpected, preserved = check_version_publication(MANIFEST, version, "")
    manifest = load_manifest(MANIFEST, with_channel_contracts=True)
    for package in manifest["python_packages"]:
        if package.get("publish") == "pypi":
            name = re.sub(r"[-_.]+", "-", package["package"]).lower()
            for registry in manifest["channel_contracts"]["pypi"]["registries"]:
                if (
                    registry_version_state(
                        registry["version_lookup_url"].format(
                            name=name, version=version
                        )
                    )
                    == "published"
                ):
                    return True
    return bool(unexpected or preserved)


def bump_files(old, new):
    """Update the workspace version, local dependency pins, Python version and lockfile."""
    changed = {}
    for path in (ROOT / "Cargo.toml", PYPROJECT):
        text = path.read_text()
        updated, count = re.subn(
            r'^version = "' + re.escape(old) + r'"$',
            f'version = "{new}"',
            text,
            flags=re.MULTILINE,
        )
        if count != 1:
            raise ValueError(f"{path}: expected one version {old}")
        changed[path] = updated
    for path in [ROOT / "Cargo.toml", *sorted((ROOT / "crates").glob("*/Cargo.toml"))]:
        text = changed.get(path, path.read_text())
        updated = re.sub(
            r"(?m)^(?=[^\n]*\bpath\s*=)(?=[^\n]*\bversion\s*=)[^\n]+$",
            lambda m: re.sub(
                r'(version\s*=\s*")(=?)' + re.escape(old) + r'(")',
                rf"\g<1>\g<2>{new}\g<3>",
                m.group(),
            ),
            text,
        )
        if updated != text:
            changed[path] = updated
    lock = ROOT / "Cargo.lock"
    blocks = lock.read_text().split("\n[[package]]\n")
    count = 0
    for index, block in enumerate(blocks):
        if (
            f'version = "{old}"' in block.split("\n")
            and "\nsource = " not in f"\n{block}"
        ):
            blocks[index] = block.replace(f'version = "{old}"', f'version = "{new}"', 1)
            count += 1
    if not count:
        raise ValueError("Cargo.lock has no workspace packages at the old version")
    changed[lock] = "\n[[package]]\n".join(blocks)
    for path, text in changed.items():
        path.write_text(text)
    return list(changed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    config = tomllib.loads(MANIFEST.read_text())["prerelease"]
    branch = git("branch", "--show-current")
    if (
        not branch
        or branch in config["protected_branches"]
        or git("status", "--porcelain", "--untracked-files=no")
    ):
        raise ValueError("prerelease requires a clean, attached, non-protected branch")
    base = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"][
        "version"
    ]
    match = re.fullmatch(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)", base)
    if not match:
        raise ValueError("workspace version must be a stable X.Y.Z version")
    major, minor, patch = map(int, match.groups())
    tags = set(git("tag", "--list").splitlines())
    if not args.dry_run:
        tags.update(
            line.split("refs/tags/", 1)[1]
            for line in git("ls-remote", "--tags", "--refs", "origin").splitlines()
        )
    for _ in range(100):
        version = f"{major}.{minor}.{patch}"
        tag = config["tag_prefix"] + version
        if (
            tag not in tags
            and f"v{version}" not in tags
            and (args.dry_run or not published(version))
        ):
            break
        patch += 1
    else:
        raise ValueError("no unused patch version found")
    if args.dry_run:
        print(f"would create {tag} from {branch}; workspace version {base}")
        if version != base:
            print(f"would update lockstep versions to {version} before tagging")
        print("dry-run is local-only; the real run checks remote tags and registries")
        return
    if version != base:
        paths = bump_files(base, version)
        git("add", "--", *(str(path.relative_to(ROOT)) for path in paths))
        git("commit", "-m", f"chore(release): bump prerelease to {version}")
    preflight = tomllib.loads((ROOT / "release/publish-preflight.toml").read_text())
    checks = [check for check in preflight["checks"] if check["id"] == "benchmark-pass"]
    if len(checks) != 1:
        raise ValueError("preflight must declare exactly one benchmark-pass check")
    subprocess.run(shlex.split(checks[0]["run"]), cwd=ROOT, check=True)
    commit = git("rev-parse", "HEAD")
    git("tag", "-a", tag, "-m", f"Prerelease {version}", commit)
    git("push", "--atomic", "origin", f"HEAD:refs/heads/{branch}", f"refs/tags/{tag}")
    print(f"created and pushed {tag} from {commit}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        raise SystemExit(f"prerelease tag: {error}") from error
