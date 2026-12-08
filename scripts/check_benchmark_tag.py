#!/usr/bin/env python3
"""Release preflight benchmark gate. No campaign is run here.

Passes only when all three hold for the selected workspace-version tag:

1. the selected tag exists on origin;
2. a committed campaign records that tag's commit as its measured source;
3. no measured path differs between the tag and HEAD.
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


def module_at(root: Path, name: str, relative: str):
    spec = importlib.util.spec_from_file_location(name, root / relative)
    if spec is None or spec.loader is None:
        raise GateError(f"missing benchmark verifier {relative}")
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(root / "scripts/benchmark"))
    spec.loader.exec_module(module)
    return module


def report_naming(root, commit, benchmark):
    directory = f"site/benchmarks/{benchmark}"
    paths = output(root, "ls-tree", "-r", "--name-only", "HEAD", "--", directory)
    candidates = []
    for path in paths.splitlines():
        if path.endswith(".json"):
            payload = json.loads(output(root, "show", f"HEAD:{path}"))
            provenance = payload.get("provenance", {})
            if provenance.get("measured_commit") == commit:
                key = (
                    provenance["utc"],
                    provenance["campaign_id"],
                    payload.get("revision", 0),
                )
                candidates.append((key, path, payload))
    if not candidates:
        raise GateError(
            f"no committed campaign under benchmark-{benchmark} data names commit {commit}"
        )
    candidates.sort(key=lambda item: item[0], reverse=True)
    if len(candidates) > 1 and candidates[0][0] == candidates[1][0]:
        raise GateError("ambiguous newest campaign revision")
    _, path, payload = candidates[0]
    require_added_after(root, commit, path)
    return path, payload


def verify_report(root, commit, tag, benchmark, report, config):
    converter = module_at(
        root, "report_converter", "scripts/reports/benchmark/convert.py"
    )
    provenance = report["provenance"]
    if (
        provenance["benchmark_tag"] != tag
        or provenance["host"].split(".")[0] != config["controlled_host"]
        or provenance["account"] != config["account"]
        or provenance["controlled_host"] is not True
        or provenance["profile"] != config["profile"]
        or not str(provenance["toolchain"]).startswith(config["toolchain_prefix"])
        or provenance["harness"] != config[benchmark]["harness"]
    ):
        raise GateError(
            f"{benchmark} campaign has wrong provenance or profile (including benchmark tag)"
        )
    files = report["source"]["files"]
    if not files:
        raise GateError("missing original source files")
    for entry in files:
        if git(root, "merge-base", "--is-ancestor", entry["commit"], "HEAD").returncode:
            raise GateError("source history is not an ancestor")
        if converter.source(root, entry["commit"], entry["path"]) != entry:
            raise GateError("source blob or SHA256 mismatch")
        require_added_after(root, commit, entry["path"])
    raw = json.loads(output(root, "show", f"{files[0]['commit']}:{files[0]['path']}"))
    if benchmark == "hook":
        module_at(
            root, "hook_campaign", "scripts/benchmark/hook/campaign.py"
        ).validate_gate(raw)
        if raw.get("git_sha") != commit or raw.get("benchmark_tag") != tag:
            raise GateError("hook campaign has wrong provenance or profile")
    else:
        if raw.get("benchmark_tag") != tag:
            raise GateError("SQLite report has wrong benchmark tag")
        module_at(
            root, "sqlite_evidence", "scripts/benchmark/sqlite/evidence.py"
        ).validate(raw, commit)
    historical_config = dict(config, source_commit=files[0]["commit"])
    reconstructed = converter.convert_file(
        root, files[0]["path"], benchmark, historical_config
    )
    if reconstructed != report:
        raise GateError("data JSON differs from recomputed historical source values")


def check(root: Path = ROOT, tag: str | None = None) -> str:
    """Validate data against retained Git blobs; presentation is never read.

    Interval statistics in compact JSON are recomputed from the original Git
    blobs. Missing history fails closed. The sole integration is sc-publish's
    existing benchmark-pass check; this command never runs a benchmark.
    """
    import tomllib

    evidence_status = output(
        root,
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--",
        REPORTS,
        SQLITE_REPORTS,
        "docs/benchmarks/phase-h",
        "site/benchmarks",
    )
    if evidence_status.strip():
        raise GateError("benchmark evidence must be committed")
    try:
        tag = benchmark_tag(root, tag, use_env=False)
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
        config = tomllib.loads((root / "release/benchmark-report.toml").read_text())
        if tuple(config["measured_paths"]) != MEASURED_PATHS:
            raise GateError("configured measured path set changed")
        paths = []
        for benchmark in ("hook", "sqlite"):
            path, report = report_naming(root, commit, benchmark)
            verify_report(root, commit, tag, benchmark, report, config)
            paths.append(path)
    except Exception as exc:
        if isinstance(exc, GateError):
            raise
        raise GateError(str(exc)) from exc
    return f"{tag} at {commit}; data {', '.join(paths)}; measured paths unchanged"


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
