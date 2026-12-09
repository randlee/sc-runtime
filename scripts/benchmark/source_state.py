"""Require clean source while allowing newly generated benchmark evidence."""

from __future__ import annotations

import getpass
import html
import socket
import subprocess
import tomllib
from pathlib import Path

EVIDENCE = (
    "site/reports/benchmark-hook/",
    "site/reports/benchmark-sqlite/",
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
        ):
            continue
        raise ValueError(f"commit all source changes before measuring: {line}")


def benchmark_tag(root: Path) -> str:
    preflight_path = root / "release/publish-preflight.toml"
    preflight = tomllib.loads(preflight_path.read_text())
    configured = next(
        (
            entry.get("tag")
            for entry in preflight.get("checks", [])
            if entry.get("id") == "benchmark-pass"
        ),
        None,
    )
    if not isinstance(configured, str) or not configured.strip():
        raise ValueError("publish preflight must configure a benchmark tag")
    return configured


def on_controlled_host() -> bool:
    return (
        socket.gethostname().split(".")[0] == "rand-m5"
        and getpass.getuser() == "atmbench"
    )


def render_index(report_dir: Path, title: str) -> str:
    links = "".join(
        f'<li><a href="{html.escape(p.name.replace(".campaign.json", ".html"))}">{html.escape(p.name)}</a></li>'
        for p in sorted(report_dir.glob("*.campaign.json"), reverse=True)
    )
    return f'<!doctype html>\n<html lang="en"><meta charset="utf-8"><title>{title}</title><h1>{title}</h1><ul>{links}</ul></html>\n'
