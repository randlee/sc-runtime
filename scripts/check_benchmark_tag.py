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


def validate_sqlite_runtime(raw, commit, config):
    """Current owner-approved contract: runtime floors and accounting only.

    The original aggregate passed flag includes the retired comparison, so it
    is not an acceptance input. Recompute the runtime contract from raw runs.
    """
    import math
    import statistics

    if (
        raw.get("git_sha") != commit
        or raw.get("commits", {}).get("sc-runtime") != commit
    ):
        raise GateError("SQLite campaign has wrong measured source")
    for case in ("write", "transaction"):
        data = raw["cases"][case]
        runs = data["runs"]["sc-runtime"]
        if len(runs) != 10:
            raise GateError("SQLite campaign requires ten samples per side and case")
        if sorted(r.get("repetition") for r in runs) != list(range(10)):
            raise GateError("SQLite repetitions must be unique and complete")
        values = []
        for run in runs:
            rep = run["repetition"]
            if run.get("case") != case or run.get("side") != "sc-runtime":
                raise GateError("SQLite sample case or side mismatch")
            if run.get("execution_index") != 2 * rep + (rep % 2):
                raise GateError("SQLite sample order is not paired and alternating")
            seconds = run.get("seconds")
            if (
                type(seconds) not in (int, float)
                or not math.isfinite(seconds)
                or seconds < 20
            ):
                raise GateError("SQLite sample duration is less than 20 seconds")
            counts = [run[k] for k in ("admitted", "completed", "rows_found", "errors")]
            if (
                any(type(n) is not int or n < 0 for n in counts)
                or counts[0] == 0
                or counts[3] != 0
                or len(set(counts[:3])) != 1
            ):
                raise GateError("SQLite errors or row accounting mismatch")
            intervals = run["interval_rates"]
            if (
                type(run["interval_count"]) is not int
                or run["interval_count"] < 10
                or len(intervals) != run["interval_count"]
                or any(
                    type(v) not in (int, float) or not math.isfinite(v) or v < 0
                    for v in intervals
                )
            ):
                raise GateError("invalid SQLite interval rates")
            values.append(statistics.median(intervals))
        median = statistics.median(values)
        rates = data["rates"]["sc-runtime"]
        if (
            len(rates) != len(values)
            or any(not math.isclose(a, b, rel_tol=1e-9) for a, b in zip(rates, values))
            or not math.isclose(data["medians"]["sc-runtime"], median, rel_tol=1e-9)
        ):
            raise GateError("SQLite reported rates do not match raw samples")
        floor = config["sqlite"]["floors"][case]
        if median < floor:
            raise GateError(f"SQLite {case} rate below {floor}")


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
    primary = files[0]["path"]
    directory = REPORTS if benchmark == "hook" else SQLITE_REPORTS
    name = Path(primary).name.removesuffix(".campaign.json")
    if (
        not primary.startswith(directory + "/")
        or ".." in Path(primary).parts
        or not primary.endswith(".campaign.json")
        or raw.get("report_html") != name + ".html"
    ):
        raise GateError("invalid original report provenance")
    # Audit-file immutability is retained; HTML contents are never read.
    require_added_after(root, commit, str(Path(primary).with_name(raw["report_html"])))
    if benchmark == "hook":
        hook_module = module_at(
            root, "hook_campaign", "scripts/benchmark/hook/campaign.py"
        )
        hook_module.validate_gate(raw)
        if (
            raw.get("schema") != hook_module.CAMPAIGN_SCHEMA
            or raw.get("host") != config["controlled_host"]
            or raw.get("git_sha") != commit
            or raw.get("benchmark_tag") != tag
        ):
            raise GateError("hook campaign has wrong provenance or profile")
    else:
        if raw.get("benchmark_tag") != tag:
            raise GateError("SQLite report has wrong benchmark tag")
        campaign, samples = raw["raw_campaign"], raw["raw_samples"]
        prefix = "docs/benchmarks/phase-h/sqlite-write-results/"
        if (
            not campaign.startswith(prefix)
            or not samples.startswith(prefix)
            or ".." in Path(campaign).parts
            or ".." in Path(samples).parts
            or Path(campaign).name != "campaign.json"
            or Path(samples).name != "samples.jsonl"
            or Path(campaign).parent != Path(samples).parent
            or Path(campaign).parent.name != name
        ):
            raise GateError("invalid raw SQLite evidence paths")
        validate_sqlite_runtime(raw, commit, config)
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
