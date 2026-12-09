#!/usr/bin/env python3
"""Run the phase-h cron hook comparison and retain its JSON/HTML evidence."""

from __future__ import annotations

import argparse
import getpass
import html
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import tomllib
import sys
from datetime import datetime, timezone

BENCH = Path(__file__).resolve().parent.parent
ROOT = BENCH.parents[1]
sys.path.insert(0, str(BENCH))
from check_gate import GateHostError, assert_gate_host  # noqa: E402
from source_state import benchmark_tag, on_controlled_host, render_index  # noqa: E402
from source_state import require_clean_source  # noqa: E402

REPORT_DIR = ROOT / "site/reports/benchmark-hook"
MANIFEST = ROOT / "scripts/benchmark/hook/harness/Cargo.toml"
CAMPAIGN_SCHEMA = "sc-runtime/benchmark-hook-campaign/v1"
KINDS = {"monty", "python", "process"}
SAMPLES = 50
CEILINGS_MS = {
    "monty": {"cold": 0.5, "warm": 0.25},
    "python": {"cold": 60, "warm": 60},
    "process": {"cold": 8, "warm": 8},
}
DEFAULT_PYTHON = "/usr/bin/python3"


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


def validate_gate(payload: dict) -> None:
    cases = payload.get("cases")
    if (
        payload.get("status") != "MEASURED"
        or not isinstance(cases, list)
        or len(cases) not in (3, 4)
    ):
        raise CampaignError("hook campaign must contain all measured cases")
    if {case.get("kind") for case in cases if isinstance(case, dict)} != KINDS:
        raise CampaignError(
            "hook campaign must contain each of monty, python and process"
        )
    python_cases = [case for case in cases if case.get("kind") == "python"]
    if payload.get("format") == 2:
        versions = payload.get("python", [])
        versions_present = {
            ".".join(item.get("version", "").split()[-1].split(".")[:2])
            for item in versions
        }
        if len(python_cases) != 2 or versions_present != {"3.11", "3.15"}:
            raise CampaignError("hook campaign requires Python 3.11 and 3.15")
        if {case.get("interpreter") for case in python_cases} != {
            v["interpreter"] for v in versions
        }:
            raise CampaignError("Python cases do not match recorded interpreters")
    for case in cases:
        if case.get("input") != {"n": 41} or case.get("output") != [{"n": 42}]:
            raise CampaignError("hook input/output mismatch")
        for state in ("cold", "warm"):
            samples = case.get(f"{state}_ns")
            if (
                not isinstance(samples, list)
                or len(samples) != SAMPLES
                or any(type(n) is not int or n <= 0 for n in samples)
            ):
                raise CampaignError(f"invalid {state} samples for {case['kind']}")
            median, p99 = percentiles(samples)
            if (
                case.get(f"{state}_median_ms") != median
                or case.get(f"{state}_p99_ms") != p99
            ):
                raise CampaignError(f"invalid {state} summary for {case['kind']}")
            ceiling = CEILINGS_MS[case["kind"]][state]
            if median > ceiling:
                raise CampaignError(
                    f"{case['kind']} {state} median exceeds {ceiling} ms"
                )


def render_campaign_html(campaign: dict) -> str:
    rows = []
    for c in campaign.get("cases", []):
        rows.append(
            "<tr>"
            + "".join(
                f"<td>{html.escape(str(c.get(k, '')))}</td>"
                for k in (
                    "kind",
                    "cold_median_ms",
                    "cold_p99_ms",
                    "warm_median_ms",
                    "warm_p99_ms",
                )
            )
            + "</tr>"
        )
    return (
        '<!doctype html>\n<html lang="en"><meta charset="utf-8"><title>Hook benchmark</title>'
        f"<h1>Hook benchmark {html.escape(str(campaign.get('campaign_id', '')))}</h1>"
        f"<p>Source: {html.escape(str(campaign.get('git_sha', '')))}; tag: {html.escape(str(campaign.get('benchmark_tag', '')))}; status: {html.escape(str(campaign.get('status', '')))}. "
        "50 cold and 50 warm calls per kind through sc-cron with logging Off; times in milliseconds. Every median must meet its ceiling.</p>"
        "<table><tr><th>Kind</th><th>Cold median</th><th>Cold p99</th><th>Warm median</th><th>Warm p99</th></tr>"
        + "".join(rows)
        + f"</table><pre>{html.escape(str(campaign.get('error', '')))}</pre></html>\n"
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


def python_interpreter(env=None, run=None) -> dict:
    """Return the interpreter the harness will use and its --version output.

    Mirrors the harness rule: SC_BENCH_PYTHON, else /usr/bin/python3.
    """
    env = os.environ if env is None else env
    run = subprocess.run if run is None else run
    path = env.get("SC_BENCH_PYTHON") or DEFAULT_PYTHON
    result = run([path, "--version"], text=True, capture_output=True, check=False)
    version = result.stdout.strip() or result.stderr.strip()
    if result.returncode or not version:
        raise CampaignError(f"cannot identify python interpreter {path}")
    return {"interpreter": path, "version": version}


def run_campaign() -> dict:
    host = assert_gate_host()
    require_clean_source(ROOT)
    sha = command("git", "rev-parse", "HEAD")
    tag = benchmark_tag(ROOT)
    rustc = command("rustup", "run", "1.98.1", "rustc", "--version")
    paths = (
        os.environ.get("SC_BENCH_PYTHON") or "python3.11" + os.pathsep + "python3.15"
    ).split(os.pathsep)
    now = datetime.now(timezone.utc)
    ident = now.strftime("%Y%m%dT%H%M%SZ") + "-" + host
    payload = {
        "schema": CAMPAIGN_SCHEMA,
        "format": 2,
        "campaign_id": ident,
        "utc": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "host": host,
        "account": getpass.getuser(),
        "controlled_host": on_controlled_host(),
        "git_sha": sha,
        "benchmark_tag": tag,
        "rustc": rustc,
        "python": [],
        "cargo_profile": "release",
        "harness": "scripts/benchmark/hook/harness",
        "status": "FAIL",
        "cases": [],
    }
    try:
        python = [python_interpreter({"SC_BENCH_PYTHON": path}) for path in paths]
        payload["python"] = python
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
            env=dict(
                os.environ,
                SC_BENCH_PYTHON=os.pathsep.join(item["interpreter"] for item in python),
            ),
            text=True,
            capture_output=True,
            check=False,
        )
        if result.returncode:
            raise CampaignError(
                f"hook probe failed ({result.returncode}): {result.stderr}"
            )
        payload["cases"] = json.loads(result.stdout)["cases"]
        for case in payload["cases"]:
            for state in ("cold", "warm"):
                case[f"{state}_median_ms"], case[f"{state}_p99_ms"] = percentiles(
                    case[f"{state}_ns"]
                )
        payload["status"] = "MEASURED"
        validate_gate(payload)
    except (CampaignError, ValueError, KeyError, TypeError, OSError) as exc:
        payload["status"] = "FAIL"
        payload["error"] = str(exc)
    from report_data import build_report, finish_report

    config = tomllib.loads((ROOT / "release/benchmark-report.toml").read_text())
    data = build_report(payload, "hook", ident, config)
    data = finish_report(ROOT, data, config)
    directory = ROOT / "site/reports/benchmark/data/hook"
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{ident}-report-4.json"
    if path.exists():
        raise CampaignError(f"refusing to overwrite {path}")
    path.write_text(
        json.dumps(data, indent=2, allow_nan=False) + "\n", encoding="utf-8"
    )
    subprocess.run(
        [sys.executable, str(ROOT / "scripts/reports/benchmark/render.py")],
        cwd=ROOT,
        check=True,
    )
    print(f"retained {path.relative_to(ROOT)}")
    validate_gate(payload)
    return payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--gate",
        action="store_true",
        help="run and require every hook median to meet its ceiling",
    )
    parser.add_argument(
        "--publish", action="store_true", help="stage the retained hook reports"
    )
    parser.add_argument(
        "--show", action="store_true", help="print the report index path"
    )
    args = parser.parse_args()
    if args.publish:
        subprocess.run(
            ["git", "add", "--", "site/reports/benchmark"],
            cwd=ROOT,
            check=True,
        )
        print("staged hook reports; commit the evidence yourself")
    elif args.show:
        print(ROOT / "site/reports/benchmark/index.html")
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
