#!/usr/bin/env python3
"""Run the phase-h cron hook comparison and retain its JSON/HTML evidence."""

from __future__ import annotations

import argparse
import getpass
import json
import math
import os
from pathlib import Path
import statistics
import shutil
import subprocess
import sys
from datetime import datetime, timezone

BENCH = Path(__file__).resolve().parent.parent
ROOT = BENCH.parents[1]
sys.path.insert(0, str(BENCH))
from host_window import make_window, snapshot  # noqa: E402
from panel_data import make_vars  # noqa: E402
from source_state import (
    GateHostError,
    assert_gate_host,
    benchmark_tag,
    on_controlled_host,
)  # noqa: E402
from source_state import require_clean_source  # noqa: E402
from thresholds import load_thresholds  # noqa: E402

REPORT_DIR = ROOT / "site/reports/benchmark"
MANIFEST = ROOT / "scripts/benchmark/hook/harness/Cargo.toml"
CAMPAIGN_SCHEMA = "sc-runtime/benchmark-hook-campaign/v1"
KINDS = {"monty", "python3.11", "python3.15", "process"}
HISTORICAL_KINDS = {"monty", "python", "process"}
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


def validate_gate(payload: dict) -> None:
    cases = payload.get("cases")
    if (
        payload.get("status") not in {"MEASURED", "PASS"}
        or not isinstance(cases, list)
        or len(cases) not in {len(KINDS), len(HISTORICAL_KINDS)}
    ):
        raise CampaignError("hook campaign must contain all measured cases")
    if {case.get("kind") for case in cases if isinstance(case, dict)} not in (
        KINDS,
        HISTORICAL_KINDS,
    ):
        raise CampaignError(
            "hook campaign must contain monty, process and both Python versions"
        )
    for case in cases:
        if case.get("input") != {"n": 41} or case.get("output") != [{"n": 42}]:
            raise CampaignError("hook input/output mismatch")
        for state in ("cold", "warm"):
            samples = case.get(f"{state}_ns")
            if samples is None:
                if case.get(f"{state}_count") != SAMPLES:
                    raise CampaignError(f"invalid {state} count for {case['kind']}")
                median, p99 = (
                    case.get(f"{state}_median_ms"),
                    case.get(f"{state}_p99_ms"),
                )
                if (
                    any(
                        type(value) not in (int, float)
                        or not math.isfinite(value)
                        or value <= 0
                        for value in (median, p99)
                    )
                    or p99 < median
                ):
                    raise CampaignError(f"invalid {state} summary for {case['kind']}")
            else:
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
            ceiling = load_thresholds(ROOT)["hook"][f"{case['kind']}-{state}"]
            if median > ceiling:
                raise CampaignError(
                    f"{case['kind']}-{state} median exceeds {ceiling} ms"
                )


def command(*args: str) -> str:
    return subprocess.run(
        args, cwd=ROOT, check=True, text=True, capture_output=True
    ).stdout.strip()


def python_interpreters():
    interpreters = {}
    for version in ("3.11", "3.15"):
        name = f"python{version}"
        requested = os.environ.get(f"SC_BENCH_PYTHON_{version.replace('.', '_')}", name)
        interpreter = shutil.which(requested)
        if not interpreter:
            raise CampaignError(f"required interpreter {name} not found: {requested}")
        output = subprocess.run(
            [interpreter, "--version"], text=True, capture_output=True, check=True
        )
        actual = (output.stdout or output.stderr).strip()
        if not actual.startswith(f"Python {version}."):
            raise CampaignError(
                f"{interpreter}: expected Python {version}, got {actual}"
            )
        interpreters[name] = {"version": actual, "path": interpreter}
    return interpreters


def run_campaign() -> dict:
    host = assert_gate_host()
    require_clean_source(ROOT)
    sha = command("git", "rev-parse", "HEAD")
    tag = benchmark_tag(ROOT)
    rustc = command("rustup", "run", "1.100.1", "rustc", "--version")
    now = datetime.now(timezone.utc)
    ident = now.strftime("%Y%m%dT%H%M%SZ") + "-" + host
    payload = {
        "schema": CAMPAIGN_SCHEMA,
        "campaign_id": ident,
        "utc": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "host": host,
        "account": getpass.getuser(),
        "controlled_host": on_controlled_host(),
        "git_sha": sha,
        "branch": command("git", "branch", "--show-current") or "unavailable",
        "benchmark_tag": tag,
        "rustc": rustc,
        "cargo_profile": "release",
        "harness": "scripts/benchmark/hook/harness",
        "status": "FAIL",
        "cases": [],
    }
    try:
        interpreters = python_interpreters()
        payload["hook_pythons"] = interpreters
        window_start = snapshot()
        result = subprocess.run(
            [
                "cargo",
                "+1.100.1",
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
            env={
                **os.environ,
                **{
                    f"SC_BENCH_PYTHON_{name[6:].replace('.', '_')}": info["path"]
                    for name, info in interpreters.items()
                },
            },
        )
        payload["host_window"] = make_window(window_start, snapshot())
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
        payload["status"] = "PASS"
    except (
        CampaignError,
        OSError,
        ValueError,
        KeyError,
        TypeError,
        subprocess.CalledProcessError,
    ) as exc:
        payload["status"] = "FAIL"
        payload["error"] = str(exc)
    measurements = [
        (
            f"{case['kind']}-{state}",
            "ms",
            case.get(f"{state}_ns", []),
            load_thresholds(ROOT)["hook"][f"{case['kind']}-{state}"],
            "PASS"
            if case[f"{state}_median_ms"]
            <= load_thresholds(ROOT)["hook"][f"{case['kind']}-{state}"]
            else "FAIL",
        )
        for case in payload.get("cases", [])
        if isinstance(case, dict) and isinstance(case.get("kind"), str)
        for state in ("cold", "warm")
        if isinstance(case.get(f"{state}_ns"), list)
        and all(type(n) is int and n > 0 for n in case[f"{state}_ns"])
        and f"{state}_median_ms" in case
    ]
    panel = make_vars(
        "hook",
        payload,
        ident,
        payload["utc"],
        payload["status"],
        measurements,
        payload.get("error", ""),
    )
    panel["what_is_tested"] = (
        "Fifty cold and fifty warm invocations per kind through sc-cron with logging Off. "
        "Each call maps n=41 to n=42. Cold and warm latency are reported separately; "
        "Median latency is compared with configured ceilings."
    )
    panel_path = ROOT / "site/reports/benchmark/data" / f"hook-{ident}.json"
    panel_path.parent.mkdir(parents=True, exist_ok=True)
    if panel_path.exists():
        raise CampaignError(f"refusing to overwrite {panel_path}")
    panel_path.write_text(json.dumps(panel, indent=2) + "\n", encoding="utf-8")
    subprocess.run([sys.executable, str(BENCH / "render.py")], cwd=ROOT, check=True)
    print(f"retained {panel_path.relative_to(ROOT)}")
    validate_gate(payload)
    return payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--publish", action="store_true", help="stage the retained hook reports"
    )
    parser.add_argument(
        "--show", action="store_true", help="print the report index path"
    )
    args = parser.parse_args()
    if args.publish:
        subprocess.run([sys.executable, str(BENCH / "render.py")], cwd=ROOT, check=True)
        subprocess.run(
            [
                "git",
                "add",
                "--",
                str(REPORT_DIR.relative_to(ROOT)),
            ],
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
