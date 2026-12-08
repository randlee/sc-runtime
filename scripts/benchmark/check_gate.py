#!/usr/bin/env python3
"""Run --gate for every benchmark subsystem under scripts/benchmark/.

The gate refuses a host label other than ``rand-m5`` unless
``SC_BENCH_GATE_ALLOW_ANY_HOST=1``. The bypass is for local development only.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BENCH = Path(__file__).resolve().parent
DEFAULT_GATE_HOSTS = frozenset({"rand-m5"})
ALLOW_ANY_HOST_ENV = "SC_BENCH_GATE_ALLOW_ANY_HOST"
HOST_SAFE = re.compile(r"[^A-Za-z0-9._-]+")


class GateHostError(Exception):
    """The gate host label is not on the allowlist."""


def safe_host(label: str) -> str:
    """Sanitize a host label the same way campaign ids do."""
    cleaned = HOST_SAFE.sub("-", label.strip()).strip("-.")
    if not cleaned:
        raise GateHostError(f"host label is empty after sanitizing: {label!r}")
    return cleaned[:64]


def host_label() -> str:
    """Return ``SC_BENCH_HOST_LABEL`` or the short hostname."""
    raw = os.environ.get("SC_BENCH_HOST_LABEL")
    if raw:
        return safe_host(raw)
    node = os.uname().nodename.split(".")[0]
    return safe_host(node)


def allow_any_host() -> bool:
    """True only for the local-dev bypass. Publish preflight must not set this."""
    return os.environ.get(ALLOW_ANY_HOST_ENV) == "1"


def assert_gate_host(label: str | None = None) -> str:
    """Reject a host that is not on the allowlist.

    ``SC_BENCH_GATE_ALLOW_ANY_HOST=1`` skips the check. Any other value,
    including an unset variable, keeps the allowlist in force.
    """
    resolved = host_label() if label is None else safe_host(label)
    if allow_any_host():
        return resolved
    if resolved not in DEFAULT_GATE_HOSTS:
        allowed_list = ", ".join(sorted(DEFAULT_GATE_HOSTS))
        raise GateHostError(
            f"gate host {resolved!r} is not in the allowlist ({allowed_list}). "
            "Authoritative timings come from atmbench@rand-m5. "
            "Set SC_BENCH_GATE_ALLOW_ANY_HOST=1 only for local development."
        )
    return resolved


def discover_subsystems() -> list[str]:
    names: list[str] = []
    for entry in sorted(BENCH.iterdir()):
        if not entry.is_dir():
            continue
        if (entry / "campaign.py").is_file():
            names.append(entry.name)
    return names


def main() -> int:
    subsystems = discover_subsystems()
    missing = {"hook", "sqlite"} - set(subsystems)
    if missing:
        print(
            f"error: required benchmark subsystems missing: {', '.join(sorted(missing))}",
            file=sys.stderr,
        )
        return 1
    try:
        assert_gate_host()
    except GateHostError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    for name in subsystems:
        script = BENCH / name / "campaign.py"
        print(f"benchmark-gate: {name}", flush=True)
        completed = subprocess.run(
            [sys.executable, str(script), "--gate"],
            cwd=ROOT,
            check=False,
        )
        if completed.returncode != 0:
            return completed.returncode
    print("benchmark-gate: all subsystems passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
