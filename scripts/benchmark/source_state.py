"""Require clean source while allowing newly generated benchmark evidence."""

from __future__ import annotations

import getpass
import html
import os
import re
import shlex
import socket
import subprocess
import tomllib
from pathlib import Path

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


EVIDENCE = (
    "site/reports/benchmark/",
    "docs/benchmarks/phase-h/",
)


def require_clean_source(root: Path) -> None:
    result = subprocess.run(
        ["git", "status", "--porcelain", "--untracked-files=all"],
        cwd=root,
        text=True,
        capture_output=True,
        check=True,
    )
    for line in result.stdout.splitlines():
        status, path = line[:2], line[3:]
        if path.startswith(EVIDENCE) and (
            status in {"??", "A "}
            or (path.endswith("/index.html") and status in {" M", "M "})
            or (
                path.startswith("site/reports/benchmark/")
                and not path.startswith("site/reports/benchmark/data/")
                and status in {" M", "M "}
            )
        ):
            continue
        raise ValueError(f"commit all source changes before measuring: {line}")


def benchmark_tag(root: Path) -> str:
    preflight_path = root / "release/publish-preflight.toml"
    preflight = tomllib.loads(preflight_path.read_text())
    command = next(
        (
            entry.get("run")
            for entry in preflight.get("checks", [])
            if entry.get("id") == "benchmark-pass"
        ),
        None,
    )
    try:
        args = shlex.split(command) if isinstance(command, str) else []
    except ValueError:
        args = []
    positions = [index for index, arg in enumerate(args) if arg == "--tag"]
    if len(positions) != 1 or positions[0] + 1 >= len(args):
        raise ValueError("publish preflight must configure a benchmark tag")
    tag = args[positions[0] + 1].strip()
    if not tag or tag.startswith("-"):
        raise ValueError("publish preflight must configure a benchmark tag")
    return tag


def on_controlled_host() -> bool:
    return (
        socket.gethostname().split(".")[0] == "rand-m5"
        and getpass.getuser() == "atmbench"
    )


def render_index(report_dir: Path, title: str) -> str:
    links = "".join(
        f'<li><a href="{html.escape(p.name)}">{html.escape(p.name)}</a></li>'
        for p in sorted(report_dir.glob("*.html"), reverse=True)
        if p.name != "index.html"
    )
    return f'<!doctype html>\n<html lang="en"><meta charset="utf-8"><title>{title}</title><h1>{title}</h1><ul>{links}</ul></html>\n'
