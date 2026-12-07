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
import runpy
import subprocess
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = frozenset({"cli", "py_render", "py_hook", "monty", "production_bridge"})


class EvidenceError(Exception):
    """Committed evidence does not establish release readiness."""


# Toolchain every authoritative campaign must be measured with.
RUSTC_VERSION = "1.98.1"


def git(root: Path, *args: str) -> str:
    try:
        return subprocess.run(
            ["git", *args],
            cwd=root,
            check=True,
            text=True,
            capture_output=True,
            timeout=30,
        ).stdout
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        raise EvidenceError(f"git evidence check failed: {' '.join(args)}") from exc


def positive_number(value: object) -> bool:
    return (
        not isinstance(value, bool)
        and isinstance(value, (int, float))
        and math.isfinite(value)
        and value > 0
    )


def source_equivalent(root: Path, sha: object) -> bool:
    if not isinstance(sha, str) or not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise EvidenceError("invalid measured source SHA")
    if git(root, "rev-parse", "--verify", f"{sha}^{{commit}}").strip() != sha:
        raise EvidenceError("measured SHA is not a commit")
    if not is_ancestor(root, sha, "HEAD"):
        return False
    changes = git(
        root, "diff", "--name-status", "--no-renames", sha, "HEAD"
    ).splitlines()
    for line in changes:
        status, _, path = line.partition("\t")
        name = Path(path).name
        if (
            path.startswith("site/reports/benchmark-")
            and status != "A"
            and name != "index.html"
        ):
            return False
        benchmark_input = path.startswith("scripts/benchmark/") and not (
            path.startswith("scripts/benchmark/tests/")
            or name
            in {
                "check_release_evidence.py",
                "render_report.py",
                "check_gate.py",
                "justfile",
            }
        )
        if (
            benchmark_input
            or path.startswith(".cargo/")
            or name
            in {
                "Cargo.toml",
                "Cargo.lock",
                "rust-toolchain",
                "rust-toolchain.toml",
                "pyproject.toml",
            }
            or path.endswith((".rs", ".c", ".h", ".cpp", ".rs.txt"))
            or (path.startswith(("crates/", "python/")) and path.endswith(".py"))
            or path.endswith("measured-campaign.py.txt")
        ):
            return False
    return True


def is_ancestor(root: Path, older: str, newer: str) -> bool:
    return (
        subprocess.run(
            ["git", "merge-base", "--is-ancestor", older, newer], cwd=root, check=False
        ).returncode
        == 0
    )


def evidence_after_prerelease(root: Path, path: Path, sha: str) -> bool:
    relative = str(path.relative_to(root))
    additions = git(
        root, "log", "--diff-filter=A", "--format=%H", "--", relative
    ).splitlines()
    if not additions:
        return False
    added = additions[0]
    tags = git(root, "tag", "--merged", sha, "--list", "prerelease/v*").splitlines()
    return is_ancestor(root, sha, added) and any(
        (tag_commit := git(root, "rev-parse", f"{tag}^{{commit}}").strip()) != added
        and is_ancestor(root, tag_commit, added)
        and source_equivalent(root, tag_commit)
        for tag in tags
    )


def verify_sqlite(root: Path) -> str:
    runner = (
        root
        / "docs/benchmarks/phase-g/sqlite-copy-results/20261206T001158Z-rand-m5/measured-campaign.py.txt"
    )
    verdict = runpy.run_path(str(runner))["verdict"]
    reports = root / "site/reports/benchmark-sqlite"
    if git(
        root,
        "ls-files",
        "--others",
        "--exclude-standard",
        "--",
        str(reports.relative_to(root)),
    ).strip():
        raise EvidenceError("SQLite benchmark evidence must be committed")
    for path in sorted(reports.glob("*/campaign.json"), reverse=True):
        if not re.fullmatch(r"\d{8}T\d{6}Z-rand-m5", path.parent.name):
            raise EvidenceError(
                "SQLite report directory must use UTC timestamp and host"
            )
        payload = json.loads(path.read_text())
        sha = payload.get("commits", {}).get("sc-runtime")
        if not source_equivalent(root, sha):
            continue
        raw_path = path.with_name("samples.jsonl")
        if not evidence_after_prerelease(
            root, path, sha
        ) or not evidence_after_prerelease(root, raw_path, sha):
            raise EvidenceError(
                "SQLite campaign and raw samples must be committed after an ancestral prerelease"
            )
        samples = [json.loads(line) for line in raw_path.read_text().splitlines()]
        if (
            payload.get("host", "").split(".")[0] != "rand-m5"
            or payload.get("account") != "atmbench"
            or payload.get("controlled_host") is not True
            or payload.get("passed") is not True
            or payload.get("commits", {}).get("atm-core")
            != "08db61f4f4e5057b1f6b77301a9a6766b2224a1d"
            or len(samples) != 40
        ):
            raise EvidenceError(
                "SQLite campaign is incomplete, failed, or not from the controlled host"
            )
        for case in ("write", "transaction"):
            grouped = {
                side: [
                    sample
                    for sample in samples
                    if sample.get("case") == case and sample.get("side") == side
                ]
                for side in ("sc-runtime", "atm-core")
            }
            if verdict(case, grouped) != payload.get("cases", {}).get(case):
                raise EvidenceError(f"SQLite {case} summary differs from raw samples")
        return f"{path.relative_to(root)} source={sha} status=PASS"
    raise EvidenceError("no applicable committed SQLite campaign")


def verify_campaign(root: Path, payload: dict, path: Path, module) -> None:
    campaign_id = payload.get("campaign_id")
    if payload.get("schema") != module.CAMPAIGN_SCHEMA:
        raise EvidenceError("invalid campaign schema")
    if not isinstance(campaign_id, str) or not re.fullmatch(
        r"\d{8}T\d{6}Z-rand-m5", campaign_id
    ):
        raise EvidenceError("invalid controlled-host campaign id")
    if (
        path.name != f"{campaign_id}.campaign.json"
        or payload.get("report_html") != f"{campaign_id}.html"
    ):
        raise EvidenceError("campaign filenames do not match their id")
    try:
        when = datetime.strptime(payload["utc"], "%Y-%m-%dT%H:%M:%SZ")
    except (KeyError, TypeError, ValueError) as exc:
        raise EvidenceError("invalid campaign UTC") from exc
    if campaign_id != when.strftime("%Y%m%dT%H%M%SZ-rand-m5"):
        raise EvidenceError("campaign id does not match UTC")
    if (
        payload.get("host") != "rand-m5"
        or payload.get("cargo_profile") != "release"
        or payload.get("harness") != "crates/sc-cron/tests/sc_compose_bench.rs"
        or not str(payload.get("rustc", "")).startswith(f"rustc {RUSTC_VERSION} ")
        or payload.get("python_sc_compose") is not True
        or not str(payload.get("sc_compose_cli_version", "")).startswith("sc-compose ")
    ):
        raise EvidenceError("wrong host, profile, harness, or tool metadata")
    raw_cases = payload.get("cases")
    if (
        not isinstance(raw_cases, list)
        or len(raw_cases) != len(CASES)
        or any(not isinstance(case, dict) for case in raw_cases)
        or {case.get("id") for case in raw_cases} != CASES
    ):
        raise EvidenceError("campaign must contain all five unique required cases")
    baselines = module.load_baselines()
    expected = module.annotate_cases(raw_cases, baselines)
    for recorded, recomputed in zip(raw_cases, expected):
        if (
            recorded.get("skipped") is not False
            or recorded.get("skip_reason") is not None
            or type(recorded.get("timed_iters")) is not int
            or recorded["timed_iters"] <= 0
            or not positive_number(recorded.get("ms_per_run"))
            or not positive_number(recorded.get("total_ms"))
        ):
            raise EvidenceError("case skipped or has invalid numeric measurements")
        if not math.isclose(
            recorded["total_ms"] / recorded["timed_iters"],
            recorded["ms_per_run"],
            rel_tol=1e-5,
            abs_tol=1e-5,
        ):
            raise EvidenceError("case totals do not match per-run measurements")
        floor = recomputed["max_ms_per_run"]
        if floor is not None and not positive_number(floor):
            raise EvidenceError("invalid current baseline")
        if (
            recorded.get("max_ms_per_run") != floor
            or recorded.get("status") != recomputed["status"]
        ):
            raise EvidenceError("case status does not match current baselines")
    if payload.get("status") != module.campaign_status(expected) or payload.get(
        "status"
    ) not in {"PASS", "MEASURED"}:
        raise EvidenceError(
            "campaign is not complete and accepted by current baselines"
        )
    module.validate_gate(payload)
    actual_html = (path.parent / payload["report_html"]).read_bytes()
    if actual_html != module.render_campaign_html(payload).encode("utf-8"):
        raise EvidenceError(
            "HTML twin differs from complete canonical campaign rendering"
        )


def verify(root: Path = ROOT, require_sqlite: bool = True) -> list[str]:
    if git(root, "status", "--porcelain", "--untracked-files=no").strip():
        raise EvidenceError("tracked working tree/index must match committed HEAD")
    subsystems = sorted((root / "scripts/benchmark").glob("*/campaign.py"))
    if not subsystems:
        raise EvidenceError("no benchmark subsystems registered")
    accepted = []
    for script in subsystems:
        if script.parent.name != "monty":
            raise EvidenceError(
                f"release evidence contract required for subsystem {script.parent.name}"
            )
        spec = importlib.util.spec_from_file_location(
            "release_evidence_campaign", script
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        report_dir = root / "site/reports" / f"benchmark-{script.parent.name}"
        tracked = set(
            git(root, "ls-files", "--", str(report_dir.relative_to(root))).splitlines()
        )
        if not report_dir.is_dir() or not tracked:
            raise EvidenceError("committed benchmark reports are missing")
        if any(
            str(path.relative_to(root)) not in tracked
            for path in report_dir.iterdir()
            if path.is_file()
        ):
            raise EvidenceError("untracked benchmark report evidence must be committed")
        if any(path.is_symlink() for path in report_dir.iterdir()):
            raise EvidenceError("report evidence must be regular files")
        try:
            module.check_index(report_dir)
        except (module.CampaignError, OSError, ValueError, TypeError, KeyError) as exc:
            raise EvidenceError(str(exc)) from exc
        for path in sorted(report_dir.glob("*.campaign.json"), reverse=True):
            payload = module.load_json(path)
            if not source_equivalent(root, payload.get("git_sha")):
                continue
            if not evidence_after_prerelease(root, path, payload["git_sha"]):
                raise EvidenceError(
                    "Monty campaign must be committed after an ancestral prerelease"
                )
            # Choose the newest applicable run BEFORE accepting its result.
            # Never hide a later failure by falling back to an older success.
            try:
                verify_campaign(root, payload, path, module)
                if not evidence_after_prerelease(
                    root, path.parent / payload["report_html"], payload["git_sha"]
                ):
                    raise EvidenceError(
                        "Monty HTML must be committed after an ancestral prerelease"
                    )
            except (
                module.CampaignError,
                module.ReportError,
                OSError,
                ValueError,
                TypeError,
                KeyError,
            ) as exc:
                raise EvidenceError(
                    f"latest applicable campaign {path.name}: {exc}"
                ) from exc
            accepted.append(
                f"{path.relative_to(root)} source={payload['git_sha']} status={payload['status']}"
            )
            break
        else:
            raise EvidenceError(
                "no applicable reviewed-build evidence: release source differs from measured source"
            )
    if require_sqlite:
        accepted.append(verify_sqlite(root))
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
