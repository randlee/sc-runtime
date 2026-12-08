#!/usr/bin/env python3
"""Release preflight benchmark gate. No campaign is run here.

Passes only when all three hold for the selected workspace-version tag:

1. the selected tag exists on origin;
2. a committed campaign records that tag's commit as its measured source;
3. no measured path differs between the tag and HEAD.

Producers compute summary values once. This gate checks their consistency,
counts, flags and provenance; it does not recompute statistics from absent raw data.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import benchmark_tag

REPORTS = "site/reports/benchmark-hook"
SQLITE_REPORTS = "site/reports/benchmark-sqlite"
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


def require_added_after(root: Path, commit: str, path: str) -> None:
    added = output(
        root, "log", "--diff-filter=A", "--format=%H", "HEAD", "--", path
    ).splitlines()
    if (
        not added
        or added[-1] == commit
        or git(root, "merge-base", "--is-ancestor", commit, added[-1]).returncode
    ):
        raise GateError(f"evidence {path} was not committed after the benchmark tag")
    if output(
        root, "log", "--diff-filter=MDR", "--format=%H", "HEAD", "--", path
    ).strip():
        raise GateError(f"committed evidence {path} was changed after publication")


def campaign_naming(root: Path, commit: str, directory: str) -> tuple[str, dict]:
    listing = output(root, "ls-tree", "-r", "--name-only", "HEAD", "--", directory)
    for path in sorted(listing.splitlines(), reverse=True):
        if path.endswith(".summary.json"):
            try:
                payload = json.loads(output(root, "show", f"HEAD:{path}"))
            except ValueError as exc:
                raise GateError(f"invalid campaign JSON: {path}") from exc
            if not isinstance(payload, dict):
                raise GateError(f"invalid campaign object: {path}")
            if payload.get("git_sha") == commit:
                require_added_after(root, commit, path)
                return path, payload
    raise GateError(f"no committed summary under {directory} names commit {commit}")


def module_at(root: Path, name: str, relative: str):
    spec = importlib.util.spec_from_file_location(name, root / relative)
    if spec is None or spec.loader is None:
        raise GateError(f"missing benchmark verifier {relative}")
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(root / "scripts/benchmark"))
    spec.loader.exec_module(module)
    return module


def check(root: Path = ROOT, tag: str | None = None) -> str:
    evidence_status = output(
        root,
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--",
        REPORTS,
        SQLITE_REPORTS,
        "docs/benchmarks/phase-h",
    )
    if evidence_status.strip():
        raise GateError("benchmark evidence must be committed")
    try:
        tag = benchmark_tag(root, tag, use_env=False)
    except ValueError as exc:
        raise GateError(str(exc)) from exc
    commit = tag_commit(root, tag)
    if git(root, "merge-base", "--is-ancestor", commit, "HEAD").returncode:
        raise GateError(f"benchmark tag {tag} is not an ancestor of HEAD")
    changed = output(
        root, "diff", "--name-only", commit, "HEAD", "--", *MEASURED_PATHS
    ).splitlines()
    if changed:
        raise GateError(
            f"measured paths changed since {tag}:\n  " + "\n  ".join(changed)
        )
    hook_path, hook = campaign_naming(root, commit, REPORTS)
    sqlite_path, sqlite = campaign_naming(root, commit, SQLITE_REPORTS)
    try:
        hook_module = module_at(
            root, "hook_campaign", "scripts/benchmark/hook/campaign.py"
        )
        hook_module.validate_gate(hook)
        if (
            hook.get("benchmark_tag") != tag
            or hook.get("host") != "rand-m5"
            or hook.get("account") != "atmbench"
            or hook.get("controlled_host") is not True
            or hook.get("cargo_profile") != "release"
            or hook.get("schema") != hook_module.CAMPAIGN_SCHEMA
            or hook.get("harness") != "scripts/benchmark/hook/harness"
            or not str(hook.get("rustc", "")).startswith("rustc 1.98.1 ")
            or hook.get("report_html")
            != Path(hook_path).name.removesuffix(".summary.json") + ".summary.html"
        ):
            raise ValueError("hook campaign has wrong provenance or profile")
        hook_html = str(Path(hook_path).with_name(hook["report_html"]))
        require_added_after(root, commit, hook_html)
        if output(
            root, "show", f"HEAD:{hook_html}"
        ) != hook_module.render_campaign_html(hook):
            raise ValueError("hook HTML differs from its JSON twin")
        sqlite_module = module_at(
            root, "sqlite_evidence", "scripts/benchmark/sqlite/evidence.py"
        )
        if sqlite.get("benchmark_tag") != tag:
            raise ValueError("SQLite report has wrong benchmark tag")
        summary = sqlite_module.validate(sqlite, commit)
        if (
            sqlite.get("report_html")
            != Path(sqlite_path).name.removesuffix(".summary.json") + ".summary.html"
        ):
            raise ValueError("invalid SQLite summary HTML name")
        sqlite_html = sqlite_path.removesuffix(".summary.json") + ".summary.html"
        require_added_after(root, commit, sqlite_html)
        if output(root, "show", f"HEAD:{sqlite_html}") != sqlite_module.render(
            sqlite, summary
        ):
            raise ValueError("SQLite HTML differs from its JSON twin")
    except Exception as exc:
        if isinstance(exc, GateError):
            raise
        raise GateError(str(exc)) from exc
    return f"{tag} at {commit}; hook {hook_path}; SQLite {sqlite_path}; measured paths unchanged"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tag", help="benchmark tag (default: benchmark-v<workspace-version>)"
    )
    args = parser.parse_args()
    try:
        print(f"benchmark gate: OK: {check(tag=args.tag)}")
        return 0
    except GateError as exc:
        print(f"benchmark gate: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
