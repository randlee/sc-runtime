#!/usr/bin/env python3
"""Run the existing paired SQLite workload on the controlled benchmark host."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import on_controlled_host, require_clean_source

RUNNER = (
    ROOT
    / "docs/benchmarks/phase-g/sqlite-copy-results/20261206T001158Z-rand-m5/measured-campaign.py.txt"
)
MANIFEST = ROOT / "scripts/benchmark/sqlite/runtime/Cargo.toml"
RESULTS = Path.home() / ".local/state/sc-runtime/benchmark-sqlite"
REFERENCE = "08db61f4f4e5057b1f6b77301a9a6766b2224a1d"
REFERENCE_HASH = "6c98846450ce09dbe0c00d3d572fc7e8870216d5684cd822861e2407e7c716c9"


def git(path: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(path), *args], check=True, text=True, capture_output=True
    ).stdout.strip()


def run_campaign() -> Path:
    if not on_controlled_host():
        raise ValueError("SQLite campaign must run as atmbench on rand-m5")
    require_clean_source(ROOT)
    reference = Path(
        os.environ.get(
            "SC_SQLITE_REFERENCE",
            "/Users/atmbench/atm-evidence/phase-g2-copy-4b2a54b/reference-probe",
        )
    )
    reference_source = Path(
        os.environ.get(
            "SC_SQLITE_REFERENCE_SOURCE",
            "/Users/atmbench/github/sc-phase-g2-54-reference",
        )
    )
    if not reference.is_file() or not os.access(reference, os.X_OK):
        raise ValueError(
            "reference probe missing; prepare the phase-g reference binary first"
        )
    if hashlib.sha256(reference.read_bytes()).hexdigest() != REFERENCE_HASH:
        raise ValueError("reference probe does not match the qualified phase-g binary")
    if git(reference_source, "rev-parse", "HEAD") != REFERENCE or git(
        reference_source, "status", "--porcelain", "--untracked-files=no"
    ):
        raise ValueError("reference checkout must be clean at atm-core 08db61f4")
    name = datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ-rand-m5")
    output = RESULTS / name
    if output.resolve().is_relative_to(ROOT.resolve()):
        raise ValueError("raw benchmark directory must be outside the repository")
    output.mkdir(parents=True, exist_ok=False)
    build_env = dict(os.environ, CARGO_BUILD_JOBS="4")
    with (output / "build.log").open("w") as build_log:
        subprocess.run(
            [
                "cargo",
                "+1.98.1",
                "build",
                "--release",
                "--locked",
                "--manifest-path",
                str(MANIFEST),
            ],
            cwd=ROOT,
            env=build_env,
            stdout=build_log,
            stderr=build_log,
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
    cmd = [
        sys.executable,
        str(RUNNER),
        "--runtime",
        str(runtime),
        "--reference",
        str(reference),
        "--runtime-source",
        str(ROOT),
        "--reference-source",
        str(reference_source),
        "--output",
        str(output / "campaign.json"),
    ]
    start = datetime.now(UTC).isoformat()
    with (
        (output / "samples.jsonl").open("w", encoding="utf-8") as samples,
        (output / "stderr.log").open("w", encoding="utf-8") as errors,
    ):
        result = subprocess.run(
            cmd, cwd=ROOT, stdout=samples, stderr=errors, check=False
        )
    (output / "runtime-sha256.txt").write_text(
        hashlib.sha256(runtime.read_bytes()).hexdigest() + "\n", encoding="utf-8"
    )
    if not (output / "campaign.json").is_file():
        (output / "campaign.json").write_text(
            json.dumps(
                {
                    "commits": {
                        "sc-runtime": git(ROOT, "rev-parse", "HEAD"),
                        "atm-core": REFERENCE,
                    },
                    "host": "rand-m5",
                    "passed": False,
                    "cases": {},
                    "rustc": subprocess.run(
                        ["rustc", "+1.98.1", "--version"],
                        check=True,
                        capture_output=True,
                        text=True,
                    ).stdout.strip(),
                }
            )
        )
    branch = subprocess.run(
        ["git", "symbolic-ref", "--short", "-q", "HEAD"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    ).stdout.strip()
    (output / "provenance.json").write_text(
        json.dumps(
            {
                "source_branch": branch or None,
                "runner_exit": result.returncode,
                "reference_sha256": REFERENCE_HASH,
                "start_utc": start,
                "end_utc": datetime.now(UTC).isoformat(),
                "contention": os.environ.get(
                    "SC_BENCH_CONTENTION",
                    "Unavailable; operator did not record contention.",
                ),
            }
        )
        + "\n"
    )
    print(f"raw data kept outside Git: {output}")
    return output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gate", action="store_true")
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--show", action="store_true")
    args = parser.parse_args()
    reports = ROOT / "site/reports/benchmark-sqlite"
    campaigns = sorted(reports.glob("*.summary.json"))
    if args.publish:
        if not campaigns:
            raise ValueError("no measured SQLite summary to publish")
        subprocess.run(
            ["git", "add", "--", "site/reports/benchmark-sqlite"], cwd=ROOT, check=True
        )
        print("staged compact SQLite summaries and reports")
    elif args.show:
        print(campaigns[-1] if campaigns else "no SQLite campaigns")
    else:
        output = run_campaign()
        subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts/benchmark/sqlite/publish.py"),
                str(output / "campaign.json"),
            ],
            cwd=ROOT,
            check=True,
        )
        from evidence import load, validate

        summary = load(reports / (output.name + ".summary.json"))
        validate(summary, git(ROOT, "rev-parse", "HEAD"))
        print("run benchmark-publish sqlite to stage the summary and HTML report")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        print(f"SQLite benchmark: {exc}", file=sys.stderr)
        raise SystemExit(1)
