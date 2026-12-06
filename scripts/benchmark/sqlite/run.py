#!/usr/bin/env python3
"""Run the controlled 40-sample paired SQLite campaign.

Build the release probes first: just benchmark sqlite --build
--reference-source <atm-core-checkout>. The runner and build instructions are
documented in docs/benchmarks/phase-g/sqlite-copy.md. The campaign must run on
atmbench@rand-m5 and takes at least about 13 minutes. It writes a JSON report.
"""

import argparse
import getpass
import platform
import hashlib
import json
import os
import signal
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from evidence import require_committed_reports  # noqa: E402

RUNNER = Path(__file__).resolve().parent / "paired.py"
from paired import REFERENCE_SHA
from render import campaign_html, index_html


def check_toolchain() -> None:
    rustc = subprocess.run(
        ["rustup", "run", "1.98.1", "rustc", "--version"],
        text=True,
        capture_output=True,
        check=True,
    )
    if not rustc.stdout.startswith("rustc 1.98.1 "):
        raise ValueError("wrong Rust toolchain")


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "--reference-source",
        type=Path,
        default=os.environ.get("SC_SQLITE_REFERENCE_SOURCE"),
        help="atm-core checkout used to build the reference probe (or SC_SQLITE_REFERENCE_SOURCE)",
    )
    parser.add_argument(
        "--runtime-source",
        type=Path,
        default=ROOT,
        help="sc-runtime checkout used to build the runtime probe",
    )
    parser.add_argument(
        "--probe-dir",
        type=Path,
        default=ROOT / "target/benchmark/sqlite",
        help="directory used by sqlite/build.py",
    )
    args = parser.parse_args()
    suffix = ".exe" if os.name == "nt" else ""
    runtime = (
        args.probe_dir / "runtime-harness/target/release" / ("runtime-probe" + suffix)
    )
    reference = (
        args.probe_dir
        / "reference-harness/target/release"
        / ("reference-probe" + suffix)
    )
    missing = [
        str(path)
        for path in (runtime, reference)
        if not path.is_file() or not os.access(path, os.X_OK)
    ]
    if missing or not args.reference_source:
        print(
            "SQLite benchmark requires built release probes and the reference checkout.\nMissing: "
            + (", ".join(missing) if missing else "--reference-source")
            + "\nBuild: just benchmark sqlite --build --reference-source <atm-core-checkout>\nSee docs/benchmarks/phase-g/sqlite-copy.md.",
            file=sys.stderr,
        )
        return 2
    if platform.node().split(".")[0] != "rand-m5" or getpass.getuser() != "atmbench":
        print(
            "SQLite benchmarks must run as atmbench on rand-m5; see docs/benchmarks/phase-g/sqlite-copy.md.",
            file=sys.stderr,
        )
        return 2
    try:
        metadata = json.loads((args.probe_dir / "probes.json").read_text())
        for side, binary, source in (
            ("runtime", runtime, args.runtime_source),
            ("reference", reference, Path(args.reference_source)),
        ):
            status = subprocess.check_output(
                [
                    "git",
                    "-C",
                    str(source),
                    "status",
                    "--porcelain",
                    "--untracked-files=normal",
                ],
                text=True,
            )
            if status.strip():
                raise ValueError(f"{side} source checkout is dirty")
            revision = subprocess.check_output(
                ["git", "-C", str(source), "rev-parse", "HEAD"], text=True
            ).strip()
            if side == "reference" and revision != REFERENCE_SHA:
                raise ValueError(f"reference must be at {REFERENCE_SHA}")
            if (
                metadata[side]["revision"] != revision
                or metadata[side]["sha256"]
                != hashlib.sha256(binary.read_bytes()).hexdigest()
            ):
                raise ValueError(
                    f"{side} probe does not match its recorded source or binary hash"
                )
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(
            f"Invalid or stale SQLite probes: {error}. Rebuild with just benchmark sqlite --build --reference-source {args.reference_source}; see docs/benchmarks/phase-g/sqlite-copy.md.",
            file=sys.stderr,
        )
        return 2
    try:
        check_toolchain()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(
            f"SQLite benchmark needs Rust 1.98.1: {error}. Install it with rustup toolchain install 1.98.1; see docs/benchmarks/phase-g/sqlite-copy.md.",
            file=sys.stderr,
        )
        return 2
    try:
        require_committed_reports()
    except RuntimeError as error:
        print(error, file=sys.stderr)
        return 2
    report_dir = ROOT / "site/reports/benchmark-sqlite"
    report_dir.mkdir(parents=True, exist_ok=True)
    campaign_id = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    output = report_dir / (campaign_id + ".campaign.json")
    samples_path = report_dir / (campaign_id + ".samples.jsonl")
    report_path = report_dir / (campaign_id + ".html")
    cmd = [
        sys.executable,
        str(RUNNER),
        "--runtime",
        str(runtime.resolve()),
        "--reference",
        str(reference.resolve()),
        "--runtime-source",
        str(args.runtime_source.resolve()),
        "--reference-source",
        str(Path(args.reference_source).resolve()),
        "--output",
        str(output),
    ]
    print(f"SQLite campaign report: {output}", flush=True)

    def interrupted(_signum, _frame):
        raise KeyboardInterrupt

    # Stream samples into an append-only evidence file as well as the terminal.
    with samples_path.open("x", encoding="utf-8") as samples:
        process = subprocess.Popen(
            cmd, cwd=ROOT, stdout=subprocess.PIPE, text=True, bufsize=1
        )
        assert process.stdout is not None
        previous_term = signal.signal(signal.SIGTERM, interrupted)
        try:
            with process.stdout:
                for index, line in enumerate(process.stdout, 1):
                    sample = json.loads(line)
                    sample["observed_at_utc"] = datetime.now(timezone.utc).isoformat()
                    samples.write(json.dumps(sample, allow_nan=False) + "\n")
                    samples.flush()
                    print(f"Recorded sample {index}", flush=True)
            result = process.wait()
        except (ValueError, TypeError) as error:
            print(f"Invalid SQLite sample: {error}", file=sys.stderr)
            if process.poll() is None:
                process.terminate()
            process.wait()
            result = 1
        except KeyboardInterrupt:
            if process.poll() is None:
                process.terminate()
            process.wait()
            result = 130
        finally:
            signal.signal(signal.SIGTERM, previous_term)
    try:
        report = json.loads(output.read_text()) if output.is_file() else None
    except (OSError, ValueError) as error:
        print(f"Invalid SQLite campaign output: {error}", file=sys.stderr)
        report = None
        result = 1
    if report is None:
        report = {
            "passed": False,
            "error": f"campaign exited {result} without a complete report",
        }
        if result == 130:
            report["interrupted"] = True
    # Probe revisions were verified before the runner started; preserve them
    # even when an interrupted runner never writes its own campaign JSON.
    report.setdefault(
        "commits",
        {
            "sc-runtime": metadata["runtime"]["revision"],
            "atm-core": metadata["reference"]["revision"],
        },
    )
    report["probes"] = metadata
    report["raw_samples"] = samples_path.name
    output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    report_path.write_text(campaign_html(report, output.name, samples_path.name))
    names = [path.name for path in report_dir.glob("*.campaign.json")]
    (report_dir / "index.html").write_text(index_html(names))
    print(
        f"Review and commit ALL campaign files under {report_dir}, including failures, then push them to the review branch."
    )
    return result


if __name__ == "__main__":
    raise SystemExit(main())
