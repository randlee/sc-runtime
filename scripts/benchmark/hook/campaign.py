#!/usr/bin/env python3
"""Run the phase-h cron hook comparison and retain its JSON/HTML evidence."""

from __future__ import annotations

import argparse
import getpass
import json
import math
import os
import statistics
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

BENCH = Path(__file__).resolve().parent.parent
ROOT = BENCH.parents[1]
sys.path.insert(0, str(BENCH))
from check_gate import GateHostError, assert_gate_host
from source_state import (
    benchmark_tag,
    on_controlled_host,
    render_index,
    require_clean_source,
)

REPORT_DIR = ROOT / "site/reports/benchmark-hook"
MANIFEST = ROOT / "scripts/benchmark/hook/harness/Cargo.toml"
CAMPAIGN_SCHEMA = "sc-runtime/benchmark-hook-summary/v1"
KINDS = {"monty", "python", "process"}
SAMPLES = 50


class CampaignError(Exception):
    pass


def load_json(path: Path) -> dict:
    result = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(result, dict):
        raise CampaignError(f"{path}: expected a JSON object")
    return result


def percentiles(samples: list[int]) -> tuple[float, float]:
    ordered = sorted(samples)
    return statistics.median(ordered) / 1_000_000, ordered[
        math.ceil(len(ordered) * 0.99) - 1
    ] / 1_000_000


def summarize(payload: dict) -> dict:
    """Convert measured arrays once; only values and provenance are published."""
    result = {
        key: payload.get(key)
        for key in (
            "campaign_id",
            "git_sha",
            "source_branch",
            "benchmark_tag",
            "host",
            "account",
            "controlled_host",
            "rustc",
            "cargo_profile",
            "harness",
            "utc",
            "start_utc",
            "end_utc",
            "contention",
            "status",
            "error",
        )
        if key in payload
    }
    result["schema"] = CAMPAIGN_SCHEMA
    result["source_branch"] = payload.get("source_branch")
    result["cases"] = []
    for case in payload.get("cases", []):
        row = {
            "kind": case["kind"],
            "output_matches": case.get("input") == {"n": 41}
            and case.get("output") == [{"n": 42}],
            "error_count": case.get("error_count", 0),
        }
        for state in ("cold", "warm"):
            samples = case[state + "_ns"]
            if not samples or any(type(n) is not int or n <= 0 for n in samples):
                raise CampaignError("invalid hook measurements")
            median, p99 = percentiles(samples)
            row.update(
                {
                    state + "_count": len(samples),
                    state + "_median_ms": median,
                    state + "_p99_ms": p99,
                }
            )
        result["cases"].append(row)
    result["report_html"] = result["campaign_id"] + ".summary.html"
    return result


def validate_gate(payload: dict) -> None:
    """Validate summary consistency; raw timings and outputs are not retained."""
    from source_state import require_summary_values

    require_summary_values(payload)
    cases = payload.get("cases")
    if (
        payload.get("schema") != CAMPAIGN_SCHEMA
        or payload.get("status") != "MEASURED"
        or not isinstance(cases, list)
        or len(cases) != len(KINDS)
    ):
        raise CampaignError("hook summary must contain all measured cases")
    if {c.get("kind") for c in cases if isinstance(c, dict)} != KINDS:
        raise CampaignError("hook summary requires each of monty, python and process")
    for case in cases:
        if case.get("output_matches") is not True:
            raise CampaignError("hook input/output mismatch")
        if type(case.get("error_count")) is not int or case["error_count"] != 0:
            raise CampaignError("hook summary has errors")
        for state in ("cold", "warm"):
            if (
                type(case.get(state + "_count")) is not int
                or case[state + "_count"] != SAMPLES
            ):
                raise CampaignError(f"invalid {state} sample count")
            median, p99 = case.get(state + "_median_ms"), case.get(state + "_p99_ms")
            if (
                any(
                    type(n) not in (int, float) or not math.isfinite(n) or n <= 0
                    for n in (median, p99)
                )
                or median > p99
            ):
                raise CampaignError(f"invalid {state} summary")


def render_campaign_html(campaign: dict) -> str:
    from reporting import provenance
    from reporting import render as render_report

    rows = [
        {
            "case_id": c["kind"],
            "description": f"Cold median {c['cold_median_ms']:.6f}, p99 {c['cold_p99_ms']:.6f} ms; warm median {c['warm_median_ms']:.6f}, p99 {c['warm_p99_ms']:.6f} ms. 50 cold + 50 warm; expected output matched: {c['output_matches']}.",
            "outcome": "MEASURED" if campaign["status"] == "MEASURED" else "FAIL",
        }
        for c in campaign.get("cases", [])
    ]
    return render_report(
        "Hook benchmark",
        campaign["status"],
        rows,
        provenance(campaign),
        samples=sum(
            c.get("cold_count", 0) + c.get("warm_count", 0)
            for c in campaign.get("cases", [])
        ),
        errors=sum(c.get("error_count", 0) for c in campaign.get("cases", [])),
        description="Monty, Python and process hooks through sc-cron. Milliseconds; report-only, no latency threshold.",
        templates=BENCH / "templates",
        summary=campaign,
    )


def check_index(report_dir: Path) -> None:
    if (report_dir / "index.html").read_text(encoding="utf-8") != render_index(
        report_dir, "Hook benchmarks"
    ):
        raise CampaignError("hook report index is stale")


def write_index(report_dir: Path) -> None:
    (report_dir / "index.html").write_text(
        render_index(report_dir, "Hook benchmarks"), encoding="utf-8"
    )


def command(*args: str) -> str:
    return subprocess.run(
        args, cwd=ROOT, check=True, text=True, capture_output=True
    ).stdout.strip()


def run_campaign() -> dict:
    host = assert_gate_host()
    require_clean_source(ROOT)
    sha = command("git", "rev-parse", "HEAD")
    tag = benchmark_tag(ROOT)
    rustc = command("rustup", "run", "1.98.1", "rustc", "--version")
    now = datetime.now(UTC)
    ident = now.strftime("%Y%m%dT%H%M%SZ") + "-" + host
    payload = {
        "schema": CAMPAIGN_SCHEMA,
        "campaign_id": ident,
        "utc": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "host": host,
        "account": getpass.getuser(),
        "controlled_host": on_controlled_host(),
        "git_sha": sha,
        "benchmark_tag": tag,
        "rustc": rustc,
        "cargo_profile": "release",
        "harness": "scripts/benchmark/hook/harness",
        "status": "FAIL",
        "source_branch": subprocess.run(
            ["git", "symbolic-ref", "--short", "-q", "HEAD"],
            cwd=ROOT,
            text=True,
            capture_output=True,
            check=False,
        ).stdout.strip()
        or None,
        "start_utc": now.isoformat(),
        "contention": os.environ.get(
            "SC_BENCH_CONTENTION", "Unavailable; operator did not record contention."
        ),
        "cases": [],
    }
    try:
        result = subprocess.run(
            [
                "cargo",
                "+1.98.1",
                "run",
                "--release",
                "--locked",
                "--manifest-path",
                str(MANIFEST),
            ],
            cwd=ROOT,
            text=True,
            capture_output=True,
            check=False,
        )
        if result.returncode:
            print(result.stderr, file=sys.stderr)
            raise CampaignError(f"hook probe failed ({result.returncode})")
        payload["cases"] = json.loads(result.stdout)["cases"]
        payload["status"] = "MEASURED"
        payload = summarize(payload)
        validate_gate(payload)
    except (CampaignError, ValueError, KeyError, TypeError) as exc:
        payload["status"] = "FAIL"
        payload["error"] = str(exc)
        payload["cases"] = []
    payload["end_utc"] = datetime.now(UTC).isoformat()
    payload["report_html"] = ident + ".summary.html"
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    path = REPORT_DIR / f"{ident}.summary.json"
    if path.exists():
        raise CampaignError(f"refusing to overwrite {path}")
    payload["report_html"] = f"{ident}.summary.html"
    path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    (REPORT_DIR / payload["report_html"]).write_text(
        render_campaign_html(payload), encoding="utf-8"
    )
    write_index(REPORT_DIR)
    print(f"retained {path.relative_to(ROOT)}")
    validate_gate(payload)
    return payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--gate",
        action="store_true",
        help="run and require complete measurements; no latency threshold",
    )
    parser.add_argument(
        "--publish", action="store_true", help="stage the retained hook reports"
    )
    parser.add_argument(
        "--show", action="store_true", help="print the report index path"
    )
    args = parser.parse_args()
    if args.publish:
        check_index(REPORT_DIR)
        subprocess.run(
            ["git", "add", "--", str(REPORT_DIR.relative_to(ROOT))],
            cwd=ROOT,
            check=True,
        )
        print("staged hook reports; commit the evidence yourself")
    elif args.show:
        print(REPORT_DIR / "index.html")
    else:
        run_campaign()
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (
        CampaignError,
        GateHostError,
        OSError,
        subprocess.CalledProcessError,
        ValueError,
    ) as exc:
        print(f"hook benchmark: {exc}", file=sys.stderr)
        raise SystemExit(1)
