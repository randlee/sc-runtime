#!/usr/bin/env python3
"""Run the SQLite workload on the controlled benchmark host."""

from __future__ import annotations
import argparse
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import benchmark_tag, on_controlled_host, require_clean_source  # noqa: E402
from host_window import make_window, snapshot  # noqa: E402
from panel_data import make_vars  # noqa: E402
from thresholds import load_thresholds  # noqa: E402

TOOLCHAIN = "1.100.1"
RUNNER = ROOT / "scripts/benchmark/sqlite/measured.py"
MANIFEST = ROOT / "scripts/benchmark/sqlite/runtime/Cargo.toml"


def git(path: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(path), *args], check=True, text=True, capture_output=True
    ).stdout.strip()


def run_campaign() -> Path:
    if not on_controlled_host():
        raise ValueError("SQLite campaign must run as atmbench on rand-m5")
    require_clean_source(ROOT)
    build_env = dict(os.environ, CARGO_BUILD_JOBS="4")
    subprocess.run(
        [
            "cargo",
            f"+{TOOLCHAIN}",
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            str(MANIFEST),
        ],
        cwd=ROOT,
        env=build_env,
        check=True,
    )
    target = Path(build_env.get("CARGO_TARGET_DIR", MANIFEST.parent / "target"))
    if not target.is_absolute():
        target = ROOT / target
    runtime = target / "release/phase-h-runtime-probe"
    if not runtime.is_file():
        raise ValueError(
            "runtime probe missing after release build; check CARGO_TARGET_DIR"
        )
    name = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ-rand-m5")
    with tempfile.TemporaryDirectory(prefix="sc-sqlite-campaign-") as directory:
        output = Path(directory)
        cmd = [
            sys.executable,
            str(RUNNER),
            "--toolchain",
            TOOLCHAIN,
            "--runtime",
            str(runtime),
            "--runtime-source",
            str(ROOT),
            "--output",
            str(output / "campaign.json"),
        ]
        window_start = snapshot()
        result = subprocess.run(
            cmd, cwd=ROOT, text=True, capture_output=True, check=False
        )
        window_end = snapshot()
        campaign_file = output / "campaign.json"
        try:
            campaign = (
                json.loads(campaign_file.read_text()) if campaign_file.exists() else {}
            )
        except (OSError, ValueError):
            campaign = {}
        if not isinstance(campaign, dict):
            campaign = {}
        campaign["host_window"] = make_window(window_start, window_end)
        campaign["git_sha"] = git(ROOT, "rev-parse", "HEAD")
        campaign["branch"] = git(ROOT, "branch", "--show-current") or "unavailable"
        campaign["cargo_profile"] = "release"
        campaign["harness"] = "scripts/benchmark/sqlite/runtime"
        campaign["benchmark_tag"] = benchmark_tag(ROOT)
        measurements = [
            (
                case,
                "row writes/s",
                data.get("stats", {}),
                floor,
                "PASS"
                if data.get("passed") is True
                and data.get("run_count") == 11
                and data.get("errors") == 0
                and data.get("medians", {}).get("sc-runtime", 0) >= floor
                else "FAIL",
            )
            for case, floor in load_thresholds(ROOT)["sqlite"].items()
            if (data := campaign.get("cases", {}).get(case))
        ]
        timestamp = datetime.strptime(name[:16], "%Y%m%dT%H%M%SZ").strftime(
            "%Y-%m-%dT%H:%M:%SZ"
        )
        valid = (
            result.returncode == 0
            and len(measurements) == 2
            and campaign.get("passed") is True
            and campaign.get("commits", {}).get("sc-runtime") == campaign["git_sha"]
            and campaign.get("controlled_host") is True
            and campaign.get("host", "").split(".")[0] == "rand-m5"
            and campaign.get("account") == "atmbench"
            and all(
                item[2].get("sample_count") == 11 and item[4] == "PASS"
                for item in measurements
            )
        )
        panel = make_vars(
            "sqlite",
            campaign,
            name,
            timestamp,
            "PASS" if valid else "FAIL",
            measurements,
            campaign.get("error", "")
            or (
                f"SQLite runner exited {result.returncode}" if result.returncode else ""
            ),
        )
        if len(panel["run"]["rows"]) != 2:
            valid = False
            panel["run"]["verdict"] = "FAIL"
        panel["what_is_tested"] = (
            "Eleven 20-second processes per case. Each run value is the median interval rate; "
            "the reported median is the median of eleven run values. Writes use fresh connections."
        )
        panel_path = ROOT / "site/reports/benchmark/data" / f"sqlite-{name}.json"
        panel["zero_errors"] = {
            case: campaign.get("cases", {}).get(case, {}).get("errors") == 0
            for case in ("write", "transaction")
        }
        panel_path.parent.mkdir(parents=True, exist_ok=True)
        if panel_path.exists():
            raise ValueError(f"refusing to overwrite {panel_path}")
        panel_path.write_text(json.dumps(panel, indent=2) + "\n", encoding="utf-8")
        subprocess.run(
            [sys.executable, str(ROOT / "scripts/benchmark/render.py")],
            cwd=ROOT,
            check=True,
        )
        if not valid:
            raise ValueError("SQLite campaign failed; the failed panel was retained")
        print(f"retained {panel_path.relative_to(ROOT)}")
        return panel_path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--show", action="store_true")
    args = parser.parse_args()
    site = ROOT / "site/reports/benchmark"
    if args.publish:
        subprocess.run(
            [sys.executable, str(ROOT / "scripts/benchmark/render.py")],
            cwd=ROOT,
            check=True,
        )
        subprocess.run(
            ["git", "add", "--", str(site.relative_to(ROOT))], cwd=ROOT, check=True
        )
        print("staged SQLite evidence; commit it yourself")
    elif args.show:
        print(site / "index.html")
    else:
        run_campaign()

    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        print(f"SQLite benchmark: {exc}", file=sys.stderr)
        raise SystemExit(1)
