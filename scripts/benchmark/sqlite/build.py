#!/usr/bin/env python3
"""Build the archived paired SQLite probes against the requested source trees.

See docs/benchmarks/phase-g/sqlite-copy.md. The reference checkout must contain
atm-storage and atm-storage-rusqlite. The runtime checkout defaults to this repo.
"""

import argparse
import hashlib
import json
import os
import re
import tomllib
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
INPUTS = Path(__file__).resolve().parent / "inputs"
from paired import REFERENCE_SHA


def runtime_lock_for_version(lock: str, version: str) -> str:
    """Refresh only the two local crate versions while preserving registry pins."""
    names = {"sc-runtime-db-sqlite", "sc-storage"}
    seen = set()
    blocks = lock.split("\n[[package]]\n")
    for index, block in enumerate(blocks):
        name = re.search(r'(?m)^name = "([^"]+)"$', block)
        if (
            not name
            or name.group(1) not in names
            or re.search(r"(?m)^source = ", block)
        ):
            continue
        updated, count = re.subn(
            r'(?m)^version = "[0-9]+\.[0-9]+\.[0-9]+"$',
            f'version = "{version}"',
            block,
            count=1,
        )
        if count != 1 or name.group(1) in seen:
            raise ValueError(f"invalid local package lock entry: {name.group(1)}")
        seen.add(name.group(1))
        blocks[index] = updated
    if seen != names:
        raise ValueError("runtime lock is missing local crate entries")
    return "\n[[package]]\n".join(blocks)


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
    reference_sha = subprocess.check_output(
        ["git", "-C", str(reference), "rev-parse", "HEAD"], text=True
    ).strip()
    if reference_sha != REFERENCE_SHA:
        print(
            f"Reference must be at {REFERENCE_SHA}; got {reference_sha}. See docs/benchmarks/phase-g/sqlite-copy.md.",
            file=sys.stderr,
        )
        return 2
    metadata = {}
    for side, source in (("runtime", runtime), ("reference", reference)):
        directory = out / (side + "-harness")
        (directory / "src/workload").mkdir(parents=True, exist_ok=True)
        manifest = (
            (INPUTS / (side + "-manifest.toml"))
            .read_text()
            .replace("@SOURCE@", source.as_posix())
        )
        (directory / "Cargo.toml").write_text(manifest)
        lock = (INPUTS / (side + "-lock.toml")).read_text(encoding="utf-8")
        if side == "runtime":
            workspace = tomllib.loads(
                (runtime / "Cargo.toml").read_text(encoding="utf-8")
            )
            lock = runtime_lock_for_version(
                lock, workspace["workspace"]["package"]["version"]
            )
        (directory / "Cargo.lock").write_text(lock, encoding="utf-8")
        probe = (INPUTS / (side + "-probe.rs")).read_text(encoding="utf-8")
        (directory / "src/storage_probe.rs").write_text(
            probe.replace("@SOURCE@", source.as_posix()), encoding="utf-8"
        )
        shutil.copyfile(INPUTS / "workload.rs", directory / "src/workload/mod.rs")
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
