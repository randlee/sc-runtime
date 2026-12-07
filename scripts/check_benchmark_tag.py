#!/usr/bin/env python3
"""Release preflight benchmark gate. No campaign is run here.

Passes only when all three hold for the workspace version:

1. the tag benchmark-v<version> exists on origin;
2. a committed campaign records that tag's commit as its measured source;
3. no measured path differs between the tag and HEAD.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPORTS = "site/reports/benchmark-monty"
MEASURED_PATHS = (
    "*.rs",
    "*Cargo.toml",
    "Cargo.lock",
    "rust-toolchain*",
    "scripts/benchmark",
)


class GateError(Exception):
    """One of the three conditions does not hold."""


def git(root: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args], cwd=root, capture_output=True, text=True, timeout=60
    )


def output(root: Path, *args: str) -> str:
    result = git(root, *args)
    if result.returncode != 0:
        raise GateError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def tag_commit(root: Path, tag: str) -> str:
    ref = f"refs/tags/{tag}"
    refs = {
        name: sha
        for sha, name in (
            line.split("\t")
            for line in output(
                root, "ls-remote", "origin", ref, f"{ref}^{{}}"
            ).splitlines()
        )
    }
    commit = refs.get(f"{ref}^{{}}") or refs.get(ref)
    if commit is None:
        raise GateError(f"benchmark tag {tag} is missing on origin")
    if git(root, "cat-file", "-e", f"{commit}^{{commit}}").returncode != 0:
        output(root, "fetch", "--no-tags", "origin", ref)
    return commit


def campaign_naming(root: Path, commit: str) -> str:
    listing = output(root, "ls-tree", "-r", "--name-only", "HEAD", "--", REPORTS)
    for path in listing.splitlines():
        if path.endswith(".campaign.json"):
            payload = json.loads(output(root, "show", f"HEAD:{path}"))
            if payload.get("git_sha") == commit:
                return path
    raise GateError(f"no committed campaign under {REPORTS} names commit {commit}")


def check(root: Path = ROOT) -> str:
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    tag = f"benchmark-v{manifest['workspace']['package']['version']}"
    commit = tag_commit(root, tag)
    campaign = campaign_naming(root, commit)
    changed = output(
        root, "diff", "--name-only", commit, "HEAD", "--", *MEASURED_PATHS
    ).split()
    if changed:
        raise GateError(
            f"measured paths changed since {tag}:\n  " + "\n  ".join(changed)
        )
    return f"{tag} at {commit}, campaign {campaign}, measured paths unchanged"


def main() -> int:
    try:
        print(f"benchmark gate: OK: {check()}")
        return 0
    except GateError as exc:
        print(f"benchmark gate: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
