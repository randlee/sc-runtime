#!/usr/bin/env python3
"""Verify committed benchmark evidence without running a controlled-host campaign.

Measurements are produced and reviewed separately. This check verifies their
recorded provenance and release equivalence, not the honesty of their author;
independent quality-manager review remains required.
"""
from __future__ import annotations

import importlib.util
import json
import math
import re
import subprocess
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = frozenset({"cli", "py_render", "py_hook", "monty", "production_bridge"})
CRON_CASES = {"dispatch_due_1": 1, "dispatch_due_100": 100, "dispatch_due_1000": 1000}


class EvidenceError(Exception):
    """Committed evidence does not establish release readiness."""


# Toolchain every authoritative campaign must be measured with.
RUSTC_VERSION = "1.98.1"

def git(root: Path, *args: str) -> str:
    try:
        return subprocess.run(["git", *args], cwd=root, check=True, text=True,
                              capture_output=True, timeout=30).stdout
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        raise EvidenceError(f"git evidence check failed: {' '.join(args)}") from exc


def report_change(line: str, directories: set[str]) -> bool:
    status, _, path = line.partition("\t")
    parent, _, name = path.rpartition("/")
    if parent not in directories:
        return False
    if name == "index.html":
        return status in {"A", "M"}
    return status == "A" and bool(re.fullmatch(r"\d{8}T\d{6}Z-[A-Za-z0-9._-]+\.(?:campaign\.json|html)", name))


def positive_number(value: object) -> bool:
    return (not isinstance(value, bool) and isinstance(value, (int, float))
            and math.isfinite(value) and value > 0)


def source_equivalent(root: Path, sha: object, directories: set[str]) -> bool:
    if not isinstance(sha, str) or not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise EvidenceError("invalid measured source SHA")
    try:
        resolved = git(root, "rev-parse", "--verify", f"{sha}^{{commit}}").strip()
    except EvidenceError:
        # Squash merges may leave the measured commit outside branch ancestry.
        # Fetch only that immutable GitHub object; no benchmark host is contacted.
        git(root, "fetch", "--no-tags", "origin", sha)
        resolved = git(root, "rev-parse", "--verify", f"{sha}^{{commit}}").strip()
    if resolved != sha:
        raise EvidenceError("measured SHA is not a commit")
    changes = git(root, "diff", "--name-status", "--no-renames", sha, "HEAD").splitlines()
    if any(not report_change(line, directories) for line in changes):
        return False
    return True

def verify_cron_campaign(payload: dict, module) -> None:
    if (payload.get("user") != "atmbench"
            or payload.get("harness") != "crates/sc-cron/tests/dispatch_bench.rs"
            or payload.get("runtime") != "tokio current_thread; store calls on the blocking pool"):
        raise EvidenceError("wrong cron user, harness, or runtime")
    if not isinstance(payload.get("source"), dict) or payload["source"].get("dirty") is not False:
        raise EvidenceError("cron measured source must be clean")
    inputs = payload.get("inputs")
    expected_inputs = {
        "clock": "ManualClock, advanced 60 s before each run_due",
        "jitter": "SeqJitter::default() (zero)", "expression": "0 * * * * *",
        "job": "returns RunOutcome::Ok at once; stop check continues",
        "store": "in-memory double, no I/O",
    }
    if inputs != expected_inputs:
        raise EvidenceError("wrong cron controlled inputs")
    cases = payload.get("cases")
    if (not isinstance(cases, list) or len(cases) != len(CRON_CASES)
            or any(not isinstance(case, dict) for case in cases)
            or {case.get("id") for case in cases} != set(CRON_CASES)):
        raise EvidenceError("cron campaign must contain all three unique required cases")
    baselines = module.load_baselines()
    expected = module.annotate_cases(cases, baselines)
    for case, computed in zip(cases, expected):
        rows = CRON_CASES[case["id"]]
        metrics = ("median_ms_per_run", "ms_per_run", "min_ms_per_run", "max_ms_per_run_observed", "total_ms")
        calls = {"list_active": 1, "get": 0, "set_next": 2 * rows,
                 "record_run": rows, "stop": 0, "disable": 0}
        if (type(case.get("due_rows")) is not int or case["due_rows"] != rows
                or type(case.get("timed_iters")) is not int
                or case["timed_iters"] != 101 or type(case.get("warmup_iters")) is not int or case["warmup_iters"] != 5
                or case.get("skipped") not in (None, False) or case.get("skip_reason") is not None
                or case.get("store_calls_per_run") != calls
                or any(type(value) is not int for value in case.get("store_calls_per_run", {}).values())
                or any(not positive_number(case.get(key)) for key in metrics)):
            raise EvidenceError("cron case is incomplete or has invalid measurements")
        if (not case["min_ms_per_run"] <= case["median_ms_per_run"] <= case["max_ms_per_run_observed"]
                or not case["min_ms_per_run"] <= case["ms_per_run"] <= case["max_ms_per_run_observed"]
                or not math.isclose(case["total_ms"] / case["timed_iters"], case["ms_per_run"], rel_tol=1e-5, abs_tol=1e-5)):
            raise EvidenceError("cron case measurements are inconsistent")
        for key in ("baseline_median_ms_per_run", "max_ms_per_run"):
            value = computed[key]
            if value is not None and not positive_number(value):
                raise EvidenceError("invalid current cron baseline")
            if case.get(key) != value:
                raise EvidenceError("cron case does not match current baselines")
        if case.get("status") != computed["status"]:
            raise EvidenceError("cron case status does not match current baselines")
    if payload.get("status") != module.campaign_status(expected) or payload.get("status") not in {"PASS", "MEASURED"}:
        raise EvidenceError("cron campaign is not complete and accepted by current baselines")
    module.validate_gate(payload)


def verify_campaign(root: Path, payload: dict, path: Path, module, directories: set[str], subsystem: str = "monty") -> None:
    campaign_id = payload.get("campaign_id")
    if payload.get("schema") != module.CAMPAIGN_SCHEMA:
        raise EvidenceError("invalid campaign schema")
    if not isinstance(campaign_id, str) or not re.fullmatch(r"\d{8}T\d{6}Z-rand-m5", campaign_id):
        raise EvidenceError("invalid controlled-host campaign id")
    if path.name != f"{campaign_id}.campaign.json" or payload.get("report_html") != f"{campaign_id}.html":
        raise EvidenceError("campaign filenames do not match their id")
    try:
        when = datetime.strptime(payload["utc"], "%Y-%m-%dT%H:%M:%SZ")
    except (KeyError, TypeError, ValueError) as exc:
        raise EvidenceError("invalid campaign UTC") from exc
    if campaign_id != when.strftime("%Y%m%dT%H%M%SZ-rand-m5"):
        raise EvidenceError("campaign id does not match UTC")
    if (payload.get("host") != "rand-m5" or payload.get("cargo_profile") != "release"
            or not str(payload.get("rustc", "")).startswith(f"rustc {RUSTC_VERSION} ")):
        raise EvidenceError("wrong host, profile, harness, or tool metadata")
    if subsystem == "cron":
        verify_cron_campaign(payload, module)
        actual_html = (path.parent / payload["report_html"]).read_bytes()
        if actual_html != module.render_campaign_html(payload).encode("utf-8"):
            raise EvidenceError("HTML twin differs from complete canonical campaign rendering")
        return
    if (payload.get("harness") != "crates/sc-cron/tests/sc_compose_bench.rs"
            or payload.get("python_sc_compose") is not True
            or not str(payload.get("sc_compose_cli_version", "")).startswith("sc-compose ")):
        raise EvidenceError("wrong host, profile, harness, or tool metadata")
    raw_cases = payload.get("cases")
    if (not isinstance(raw_cases, list) or len(raw_cases) != len(CASES)
            or any(not isinstance(case, dict) for case in raw_cases)
            or {case.get("id") for case in raw_cases} != CASES):
        raise EvidenceError("campaign must contain all five unique required cases")
    baselines = module.load_baselines()
    expected = module.annotate_cases(raw_cases, baselines)
    for recorded, recomputed in zip(raw_cases, expected):
        if (recorded.get("skipped") is not False or recorded.get("skip_reason") is not None
                or type(recorded.get("timed_iters")) is not int or recorded["timed_iters"] <= 0
                or not positive_number(recorded.get("ms_per_run"))
                or not positive_number(recorded.get("total_ms"))):
            raise EvidenceError("case skipped or has invalid numeric measurements")
        if not math.isclose(recorded["total_ms"] / recorded["timed_iters"], recorded["ms_per_run"], rel_tol=1e-5, abs_tol=1e-5):
            raise EvidenceError("case totals do not match per-run measurements")
        floor = recomputed["max_ms_per_run"]
        if floor is not None and not positive_number(floor):
            raise EvidenceError("invalid current baseline")
        if recorded.get("max_ms_per_run") != floor or recorded.get("status") != recomputed["status"]:
            raise EvidenceError("case status does not match current baselines")
    if payload.get("status") != module.campaign_status(expected) or payload.get("status") not in {"PASS", "MEASURED"}:
        raise EvidenceError("campaign is not complete and accepted by current baselines")
    module.validate_gate(payload)
    actual_html = (path.parent / payload["report_html"]).read_bytes()
    if actual_html != module.render_campaign_html(payload).encode("utf-8"):
        raise EvidenceError("HTML twin differs from complete canonical campaign rendering")


def verify(root: Path = ROOT) -> list[str]:
    if git(root, "status", "--porcelain", "--untracked-files=no").strip():
        raise EvidenceError("tracked working tree/index must match committed HEAD")
    subsystems = sorted((root / "scripts/benchmark").glob("*/campaign.py"))
    if not subsystems:
        raise EvidenceError("no benchmark subsystems registered")
    directories = {f"site/reports/benchmark-{script.parent.name}" for script in subsystems}
    accepted = []
    for script in subsystems:
        if script.parent.name not in {"monty", "cron"}:
            raise EvidenceError(f"release evidence contract required for subsystem {script.parent.name}")
        spec = importlib.util.spec_from_file_location("release_evidence_campaign", script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        report_dir = root / "site/reports" / f"benchmark-{script.parent.name}"
        tracked = set(git(root, "ls-files", "--", str(report_dir.relative_to(root))).splitlines())
        if not report_dir.is_dir() or not tracked:
            raise EvidenceError("committed benchmark reports are missing")
        if any(str(path.relative_to(root)) not in tracked for path in report_dir.iterdir() if path.is_file()):
            raise EvidenceError("untracked benchmark report evidence must be committed")
        if any(path.is_symlink() for path in report_dir.iterdir()):
            raise EvidenceError("report evidence must be regular files")
        try:
            module.check_index(report_dir)
        except (module.CampaignError, OSError, ValueError, TypeError, KeyError) as exc:
            raise EvidenceError(str(exc)) from exc
        for path in sorted(report_dir.glob("*.campaign.json"), reverse=True):
            payload = module.load_json(path)
            if not source_equivalent(root, payload.get("git_sha"), directories):
                continue
            # Choose the newest applicable run BEFORE accepting its result.
            # Never hide a later failure by falling back to an older success.
            campaign_errors = (module.CampaignError, getattr(module, "ReportError", module.CampaignError),
                               OSError, ValueError, TypeError, KeyError)
            try:
                verify_campaign(root, payload, path, module, directories, script.parent.name)
            except campaign_errors as exc:
                raise EvidenceError(f"latest applicable campaign {path.name}: {exc}") from exc
            accepted.append(f"{path.relative_to(root)} source={payload['git_sha']} status={payload['status']}")
            break
        else:
            raise EvidenceError("no applicable reviewed-build evidence: release source differs from measured source")
    return accepted


def main() -> int:
    try:
        for receipt in verify():
            print(f"benchmark evidence verified: {receipt}")
        return 0
    except Exception as exc:
        print(f"benchmark evidence: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
