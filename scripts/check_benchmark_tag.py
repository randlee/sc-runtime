#!/usr/bin/env python3
"""Release preflight benchmark gate. No campaign is run here.

The tag is configured by ``--tag`` in the benchmark-pass preflight command.
Passes only when all three hold for that configured benchmark tag:

1. the selected tag exists on origin;
2. a committed campaign records that tag's commit as its measured source;
3. no measured path differs between the tag and HEAD.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import os
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import benchmark_tag

REPORTS = "site/reports/benchmark"
PANELS = REPORTS + "/data"
MEASURED_PATHS = (
    "*.rs",
    "*Cargo.toml",
    "Cargo.lock",
    "rust-toolchain*",
    "scripts/benchmark",
    ":!template",
)


class GateError(Exception):
    """One of the three conditions does not hold."""


def git(root: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        check=False,
        cwd=root,
        capture_output=True,
        text=True,
        timeout=60,
    )


def output(root: Path, *args: str) -> str:
    result = git(root, *args)
    if result.returncode != 0:
        raise GateError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def workspace_version(root: Path, rev: str) -> str | None:
    shown = git(root, "show", f"{rev}:Cargo.toml")
    if shown.returncode:
        return None
    package = tomllib.loads(shown.stdout).get("workspace", {}).get("package", {})
    return package.get("version")


def version_bump_only(root: Path, commit: str, path: str) -> bool:
    """True when ``path`` differs only by the workspace version string."""
    old_version = workspace_version(root, commit)
    new_version = workspace_version(root, "HEAD")
    if not old_version or not new_version:
        return False
    old = git(root, "show", f"{commit}:{path}")
    new = git(root, "show", f"HEAD:{path}")
    if old.returncode or new.returncode:
        return False
    if Path(path).name == "Cargo.lock":
        before, after = tomllib.loads(old.stdout), tomllib.loads(new.stdout)
        old_packages, new_packages = before.get("package", []), after.get("package", [])
        if len(old_packages) != len(new_packages):
            return False
        for left, right in zip(old_packages, new_packages):
            if left == right:
                continue
            if (
                "source" in left
                or "source" in right
                or left.get("version") != old_version
                or right.get("version") != new_version
            ):
                return False
            left["version"] = new_version
        return before == after
    placeholder = "\0workspace-version\0"
    return old.stdout.replace(f'"{old_version}"', placeholder) == new.stdout.replace(
        f'"{new_version}"', placeholder
    )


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


def added_commit(root: Path, commit: str, path: str) -> str:
    added = output(
        root, "log", "--diff-filter=A", "--format=%H", "HEAD", "--", path
    ).splitlines()
    if (
        not added
        or added[-1] == commit
        or git(root, "merge-base", "--is-ancestor", commit, added[-1]).returncode
    ):
        raise GateError(f"evidence {path} was not committed after the benchmark tag")
    return added[-1]


def without_run_notes(payload: dict) -> dict:
    result = json.loads(json.dumps(payload))
    run = result.get("run", {})
    run.pop("note", None)
    run.pop("notes", None)
    return result


def verify_panel_history(root: Path, commit: str, path: str, payload: dict) -> None:
    first = added_commit(root, commit, path)
    original = json.loads(output(root, "show", f"{first}:{path}"))
    if without_run_notes(original) != without_run_notes(payload):
        raise GateError(f"committed evidence {path} changed beyond run notes")


def rendered_bytes(root: Path, paths: list[str]) -> dict[str, bytes]:
    """Render committed benchmark inputs in isolation and return requested files."""
    with tempfile.TemporaryDirectory(prefix="benchmark-gate-") as temp_name:
        temp = Path(temp_name)
        archive = subprocess.run(
            [
                "git",
                "archive",
                "HEAD",
                "scripts/benchmark/render.py",
                "scripts/benchmark/thresholds.py",
                "scripts/benchmark/report_pack",
                "release/benchmark-thresholds.toml",
                f"{REPORTS}/data",
            ],
            cwd=root,
            stdout=subprocess.PIPE,
            check=True,
            timeout=60,
        )
        subprocess.run(
            ["tar", "-x", "-C", str(temp)],
            input=archive.stdout,
            check=True,
            timeout=60,
        )
        env = dict(os.environ)
        env["PYTHONPATH"] = str(temp / "scripts/benchmark")
        try:
            subprocess.run(
                [sys.executable, str(temp / "scripts/benchmark/render.py")],
                cwd=temp,
                env=env,
                check=True,
                capture_output=True,
                text=True,
                timeout=180,
            )
        except subprocess.CalledProcessError as exc:
            raise GateError(f"benchmark renderer failed: {exc.stderr.strip()}") from exc
        return {path: (temp / path).read_bytes() for path in paths}


def verify_rendered_reports(root: Path, commit: str, kind: str, panel: dict) -> None:
    run = panel["run"]
    page = f"{REPORTS}/{kind}-{run['title']}.xhtml"
    release_page = f"{REPORTS}/{kind}-{panel['release']}.html"
    added_commit(root, commit, page)
    expected = rendered_bytes(root, [page, release_page])
    for path, content in expected.items():
        actual = output(root, "show", f"HEAD:{path}").encode()
        if actual != content:
            raise GateError(f"committed report {path} differs from renderer output")


def campaign_naming(root: Path, commit: str, kind: str) -> tuple[str, dict]:
    listing = output(root, "ls-tree", "-r", "--name-only", "HEAD", "--", PANELS)
    for path in sorted(listing.splitlines(), reverse=True):
        if Path(path).name.startswith(kind + "-") and path.endswith(".json"):
            payload = json.loads(output(root, "show", f"HEAD:{path}"))
            if payload.get("run", {}).get("provenance", {}).get("commit") == commit:
                verify_panel_history(root, commit, path, payload)
                return path, payload
    raise GateError(f"no committed {kind} panel names commit {commit}")


def module_at(root: Path, name: str, relative: str):
    spec = importlib.util.spec_from_file_location(name, root / relative)
    if spec is None or spec.loader is None:
        raise GateError(f"missing benchmark verifier {relative}")
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(root / "scripts/benchmark"))
    spec.loader.exec_module(module)
    return module


def verify_panel(
    root: Path, commit: str, tag: str, kind: str, path: str, panel: dict
) -> None:
    from thresholds import load_thresholds

    run = panel["run"]
    provenance = run["provenance"]
    name = Path(path).stem.removeprefix(kind + "-")
    if (
        panel.get("kind") != kind
        or panel.get("release") != tag
        or run.get("title") != name
        or provenance.get("commit") != commit
        or provenance.get("tag") != tag
        or provenance.get("machine") != "rand-m5"
        or provenance.get("account") != "atmbench"
        or provenance.get("profile") != "release"
        or run.get("verdict") != "PASS"
    ):
        raise ValueError(f"{kind} panel has wrong provenance or did not pass")
    config = load_thresholds(root)
    thresholds = (
        config["sqlite"]
        if kind == "sqlite"
        else {
            f"{name}-{state}": config["hook"][f"{name}-{state}"]
            for name in ("monty", "python3.11", "python3.15", "process")
            for state in ("cold", "warm")
        }
    )
    points = [point for chart in panel["charts"] for point in chart["data"]["points"]]
    if len(points) != len(thresholds) or {p.get("series") for p in points} != set(
        thresholds
    ):
        raise ValueError(f"{kind} panel has wrong metric set")
    rows = run["rows"]
    if len(rows) != len(points):
        raise ValueError(f"{kind} panel has wrong row count")
    if kind == "sqlite" and panel.get("zero_errors") != {
        "write": True,
        "transaction": True,
    }:
        raise ValueError("SQLite zero-errors evidence missing")
    for point in points:
        name = point["series"]
        value = point.get("median")
        if type(value) not in (int, float) or not math.isfinite(value) or value <= 0:
            raise ValueError(f"invalid {kind} {name} median")
        if (kind == "sqlite" and value < thresholds[name]) or (
            kind == "hook" and value > thresholds[name]
        ):
            raise ValueError(f"{kind} {name} median violates threshold")
        if point.get("status") != "PASS":
            raise ValueError(f"{kind} {name} did not pass")
        matching = [
            r.get("cells", [])
            for r in rows
            if r.get("cells", [""])[0].startswith(name + " /")
        ]
        if (
            len(matching) != 1
            or len(matching[0]) < 12
            or matching[0][7] != str(11 if kind == "sqlite" else 50)
            or matching[0][11] != "PASS"
        ):
            raise ValueError(f"{kind} {name} has invalid sample count or verdict")
    page = f"{REPORTS}/{kind}-{run['title']}.xhtml"
    if not output(root, "show", f"HEAD:{page}").strip():
        raise ValueError(f"{kind} panel page is empty")
    verify_rendered_reports(root, commit, kind, panel)


def check(root: Path = ROOT, expected_tag: str | None = None) -> str:
    evidence_status = output(
        root,
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--",
        REPORTS,
        "docs/benchmarks/phase-h",
    )
    if evidence_status.strip():
        raise GateError("benchmark evidence must be committed")
    try:
        tag = benchmark_tag(root)
    except ValueError as exc:
        raise GateError(str(exc)) from exc
    if expected_tag is not None and expected_tag != tag:
        raise GateError("--tag must match the configured benchmark tag")
    commit = tag_commit(root, tag)
    if git(root, "merge-base", "--is-ancestor", commit, "HEAD").returncode:
        raise GateError(f"benchmark tag {tag} is not an ancestor of HEAD")
    changed = output(
        root, "diff", "--name-only", commit, "HEAD", "--", *MEASURED_PATHS
    ).splitlines()
    changed = [path for path in changed if not version_bump_only(root, commit, path)]
    if changed:
        raise GateError(
            f"measured paths changed since {tag}:\n  " + "\n  ".join(changed)
        )
    try:
        hook_path, hook = campaign_naming(root, commit, "hook")
        sqlite_path, sqlite = campaign_naming(root, commit, "sqlite")
        verify_panel(root, commit, tag, "hook", hook_path, hook)
        verify_panel(root, commit, tag, "sqlite", sqlite_path, sqlite)
    except Exception as exc:
        if isinstance(exc, GateError):
            raise
        raise GateError(str(exc)) from exc

    return f"{tag} at {commit}; hook {hook_path}; SQLite {sqlite_path}; measured paths unchanged"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tag", help="the benchmark tag configured in the preflight command"
    )
    args = parser.parse_args()
    try:
        print(f"benchmark gate: OK: {check(expected_tag=args.tag)}")
        return 0
    except GateError as exc:
        print(f"benchmark gate: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
