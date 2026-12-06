#!/usr/bin/env python3
"""Build the archived paired SQLite probes against the requested source trees.

See docs/benchmarks/phase-g/sqlite-copy.md. The reference checkout must contain
atm-storage and atm-storage-rusqlite. The runtime checkout defaults to this repo.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
EVIDENCE = ROOT / "docs/benchmarks/phase-g/sqlite-copy-results/20261206T001158Z-rand-m5"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--reference-source",
        type=Path,
        required=True,
        help="atm-core checkout (see documentation for the reference revision)",
    )
    parser.add_argument(
        "--runtime-source",
        type=Path,
        default=ROOT,
        help="sc-runtime checkout to measure",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=ROOT / "target/benchmark/sqlite",
        help="probe build directory",
    )
    args = parser.parse_args()
    runtime, reference, out = (
        p.resolve()
        for p in (args.runtime_source, args.reference_source, args.output_dir)
    )
    for path in (
        runtime / "crates/sc-runtime-db-sqlite/Cargo.toml",
        runtime / "crates/sc-storage/Cargo.toml",
        reference / "crates/atm-storage-rusqlite/Cargo.toml",
        reference / "crates/atm-storage/Cargo.toml",
    ):
        if not path.is_file():
            parser.error(
                f"missing source manifest {path}; see docs/benchmarks/phase-g/sqlite-copy.md"
            )
    for source in (runtime, reference):
        status = subprocess.run(
            [
                "git",
                "-C",
                str(source),
                "status",
                "--porcelain",
                "--untracked-files=normal",
            ],
            text=True,
            capture_output=True,
            check=False,
        )
        if status.returncode or status.stdout.strip():
            print(
                f"Source checkout must be clean before building: {source}\n{status.stderr}{status.stdout}",
                file=sys.stderr,
            )
            return 2
    metadata = {}
    for side, source, old in (
        ("runtime", runtime, "/Users/atmbench/github/sc-phase-g2-copy-4b2a54b"),
        ("reference", reference, "/Users/atmbench/github/sc-phase-g2-54-reference"),
    ):
        directory = out / (side + "-harness")
        (directory / "src/workload").mkdir(parents=True, exist_ok=True)
        manifest = (EVIDENCE / (side + "-manifest.txt")).read_text()
        lines = [
            line
            if not line.startswith('path = "/Users/atmbench/atm-evidence/')
            else 'path = "src/storage_probe.rs"'
            for line in manifest.splitlines()
        ]
        manifest = "\n".join(lines).replace(old, str(source)) + "\n\n[workspace]\n"
        (directory / "Cargo.toml").write_text(manifest)
        shutil.copyfile(EVIDENCE / (side + "-lock.txt"), directory / "Cargo.lock")
        shutil.copyfile(
            EVIDENCE / (side + "-probe.rs.txt"), directory / "src/storage_probe.rs"
        )
        shutil.copyfile(EVIDENCE / "workload.rs.txt", directory / "src/workload/mod.rs")
        cmd = [
            "cargo",
            "+1.98.1",
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            str(directory / "Cargo.toml"),
        ]
        print("Building " + side + " probe: " + " ".join(cmd), flush=True)
        env = os.environ.copy()
        env["CARGO_TARGET_DIR"] = str(directory / "target")
        result = subprocess.run(cmd, check=False, env=env)
        if result.returncode:
            print(
                "Build failed; see docs/benchmarks/phase-g/sqlite-copy.md for prerequisites and lockfile policy.",
                file=sys.stderr,
            )
            return result.returncode
        binary = (
            directory
            / "target/release"
            / (side + "-probe" + (".exe" if os.name == "nt" else ""))
        )
        revision = subprocess.check_output(
            ["git", "-C", str(source), "rev-parse", "HEAD"], text=True
        ).strip()
        metadata[side] = {
            "source": str(source),
            "revision": revision,
            "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        }
    (out / "probes.json").write_text(json.dumps(metadata, indent=2) + "\n")
    print(
        f"Built probes under {out}; run just benchmark sqlite --reference-source {reference}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
