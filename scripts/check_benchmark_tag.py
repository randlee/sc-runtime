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
    directory = f"site/reports/benchmark/data/{benchmark}"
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
    import math
    import statistics

    provenance = report["provenance"]
    if (
        provenance["benchmark_tag"] != tag
        or provenance["measured_commit"] != commit
        or provenance["host"].split(".")[0] != config["controlled_host"]
        or provenance["account"] != config["account"]
        or provenance["controlled_host"] is not True
        or provenance["profile"] != config["profile"]
        or not str(provenance["toolchain"]).startswith(config["toolchain_prefix"])
        or provenance["harness"] != config[benchmark]["harness"]
    ):
        raise GateError(f"{benchmark} campaign has wrong provenance or profile")
    sources = report.get("source", {}).get("files", [])
    if report.get("format") != 2 and not sources:
        raise GateError("missing original source files")
    if sources:
        import hashlib

        capture = "release/benchmark-provenance/rand-m5-20261208.json"
        added = output(
            root, "log", "--diff-filter=A", "--format=%H", "HEAD", "--", capture
        ).splitlines()
        if (
            added
            and output(root, "show", f"{added[-1]}:{capture}")
            != (root / capture).read_text()
        ):
            raise GateError("provenance capture changed after first commit")
        for entry in sources:
            if git(
                root, "merge-base", "--is-ancestor", entry["commit"], "HEAD"
            ).returncode:
                raise GateError("source history is not an ancestor")
            raw_bytes = subprocess.check_output(
                ["git", "show", f"{entry['commit']}:{entry['path']}"], cwd=root
            )
            blob = output(
                root, "rev-parse", f"{entry['commit']}:{entry['path']}"
            ).strip()
            if (
                blob != entry["blob"]
                or hashlib.sha256(raw_bytes).hexdigest() != entry["sha256"]
            ):
                raise GateError("source blob or SHA256 mismatch")
            require_added_after(root, commit, entry["path"])
        original = json.loads(
            output(root, "show", f"{sources[0]['commit']}:{sources[0]['path']}")
        )
        if benchmark == "sqlite":
            for metric in report["metrics"]:
                stored = metric["sides"]["sc-runtime"]["runs"]
                original_runs = original["cases"][metric["id"]]["runs"]["sc-runtime"]
                keys = (
                    "repetition",
                    "execution_index",
                    "seconds",
                    "admitted",
                    "completed",
                    "rows_found",
                    "errors",
                    "interval_count",
                    "interval_rates",
                )
                if len(stored) != len(original_runs) or any(
                    any(a.get(k) != b.get(k) for k in keys)
                    for a, b in zip(stored, original_runs)
                ):
                    raise GateError("SQLite report differs from original samples")
            if len(sources) >= 3:
                rows = [
                    json.loads(line)
                    for line in output(
                        root, "show", f"{sources[2]['commit']}:{sources[2]['path']}"
                    ).splitlines()
                ]
                recorded = [
                    r
                    for case in original["cases"].values()
                    for side in case["runs"].values()
                    for r in side
                ]
                key = lambda r: (r["case"], r["side"], r["repetition"])
                if sorted(rows, key=key) != sorted(recorded, key=key):
                    raise GateError("SQLite raw samples differ from campaign")
        else:
            original_cases = {case["kind"]: case for case in original["cases"]}
            for metric in report["metrics"]:
                kind, state = metric["id"].rsplit("-", 1)
                if (
                    next(iter(metric["sides"].values()))["samples"]
                    != original_cases[kind][state + "_ns"]
                ):
                    raise GateError("hook report differs from original samples")
    if report.get("error"):
        raise GateError(f"{benchmark} campaign failed: {report['error']}")
    metrics = {metric["id"]: metric for metric in report["metrics"]}
    if benchmark == "sqlite":
        count = {None: 10, 1: 10, 2: 11}.get(report.get("format"))
        if count is None or set(metrics) != {"write", "transaction"}:
            raise GateError("invalid SQLite campaign format or cases")
        for case, floor in config["sqlite"]["floors"].items():
            runs = metrics[case]["sides"]["sc-runtime"]["runs"]
            if len(runs) != count or sorted(run["repetition"] for run in runs) != list(
                range(count)
            ):
                raise GateError("SQLite repetitions must be unique and complete")
            values = []
            for run in runs:
                intervals = run["interval_rates"]
                counts = [
                    run[k] for k in ("admitted", "completed", "rows_found", "errors")
                ]
                seconds = run["seconds"]
                if (
                    ("side" in run and run["side"] != "sc-runtime")
                    or ("case" in run and run["case"] != case)
                    or run["execution_index"]
                    != 2 * run["repetition"] + (run["repetition"] % 2)
                    or type(seconds) not in (int, float)
                    or not math.isfinite(seconds)
                    or seconds < 20
                    or len(intervals) < 10
                    or len(intervals) != run["interval_count"]
                    or any(
                        type(v) not in (int, float) or not math.isfinite(v) or v < 0
                        for v in intervals
                    )
                    or any(type(v) is not int or v < 0 for v in counts)
                    or counts[0] == 0
                    or counts[3] != 0
                    or len(set(counts[:3])) != 1
                ):
                    raise GateError(
                        "SQLite errors or row accounting mismatch or invalid samples"
                    )
                value = statistics.median(intervals)
                if not math.isclose(run["value"], value, rel_tol=1e-9):
                    raise GateError("SQLite run median differs from interval rates")
                values.append(value)
            median = statistics.median(values)
            if median < floor or not math.isclose(
                metrics[case]["sides"]["sc-runtime"]["aggregates"]["median"],
                median,
                rel_tol=1e-9,
            ):
                raise GateError(
                    f"SQLite {case} rate below {floor} or median differs from samples"
                )
    else:
        kinds = (
            {"monty", "python3.11", "python3.15", "process"}
            if report.get("format") == 2
            else {"monty", "python", "process"}
        )
        if set(metrics) != {
            f"{kind}-{state}" for kind in kinds for state in ("cold", "warm")
        }:
            raise GateError("hook campaign requires all measured kinds")
        for kind in kinds:
            for state in ("cold", "warm"):
                metric = metrics[f"{kind}-{state}"]
                side = metric["sides"][kind]
                samples = side["samples"]
                if len(samples) != 50 or any(
                    type(n) is not int or n <= 0 for n in samples
                ):
                    raise GateError(f"invalid {state} samples for {kind}")
                median = statistics.median(samples) / 1_000_000
                if not math.isclose(side["aggregates"]["median"], median, rel_tol=1e-9):
                    raise GateError(f"{kind} {state} median differs from samples")
                if metric["input"] != {"n": 41} or metric["output"] != [{"n": 42}]:
                    raise GateError("hook input/output mismatch")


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
        "site/reports/benchmark",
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
        if config["sqlite"]["floors"] != {"write": 140000, "transaction": 24000}:
            raise GateError("configured throughput floors changed")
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
