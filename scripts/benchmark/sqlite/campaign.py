#!/usr/bin/env python3
"""Run the existing paired SQLite workload on the controlled benchmark host."""

from __future__ import annotations
import argparse
from datetime import datetime, timezone
import getpass
import hashlib
import os
from pathlib import Path
import socket
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import require_clean_source  # noqa: E402

RUNNER = (
    ROOT
    / "docs/benchmarks/phase-g/sqlite-copy-results/20261206T001158Z-rand-m5/measured-campaign.py.txt"
)
MANIFEST = ROOT / "scripts/benchmark/sqlite/runtime/Cargo.toml"
RESULTS = ROOT / "docs/benchmarks/phase-h/sqlite-write-results"
REFERENCE = "08db61f4f4e5057b1f6b77301a9a6766b2224a1d"
REFERENCE_HASH = "6c98846450ce09dbe0c00d3d572fc7e8870216d5684cd822861e2407e7c716c9"


def git(path: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(path), *args], check=True, text=True, capture_output=True
    ).stdout.strip()


def run_campaign() -> Path:
    if (
        socket.gethostname().split(".")[0] != "rand-m5"
        or getpass.getuser() != "atmbench"
    ):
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
    build_env = dict(os.environ, CARGO_BUILD_JOBS="4")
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
    output = RESULTS / name
    output.mkdir(parents=True, exist_ok=False)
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
    if result.returncode:
        raise ValueError(
            f"SQLite campaign failed ({result.returncode}); raw evidence retained at {output}"
        )
    print(f"retained {output.relative_to(ROOT)}")
    return output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gate", action="store_true")
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--show", action="store_true")
    args = parser.parse_args()
    campaigns = sorted(RESULTS.glob("*-rand-m5/campaign.json"))
    if args.publish:
        if not campaigns:
            raise ValueError("no measured SQLite campaign to publish")
        subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts/benchmark/sqlite/publish.py"),
                str(campaigns[-1]),
            ],
            cwd=ROOT,
            check=True,
        )
        subprocess.run(
            [
                "git",
                "add",
                "--",
                "docs/benchmarks/phase-h",
                "site/reports/benchmark-sqlite",
            ],
            cwd=ROOT,
            check=True,
        )
        print("staged SQLite evidence; commit it yourself")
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
        print("run benchmark-publish sqlite to stage the report and raw evidence")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        print(f"SQLite benchmark: {exc}", file=sys.stderr)
        raise SystemExit(1)
