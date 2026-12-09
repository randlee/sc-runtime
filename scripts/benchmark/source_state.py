"""Require clean source while allowing newly generated benchmark evidence."""

from __future__ import annotations

import getpass
import html
import os
import re
import socket
import subprocess
import tomllib
from pathlib import Path

EVIDENCE = (
    "site/reports/benchmark/",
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
            or (
                path.startswith("site/reports/benchmark/")
                and not path.startswith("site/reports/benchmark/data/")
                and status in {" M", "M "}
            )
        ):
            continue
        raise ValueError(f"commit all source changes before measuring: {line}")


def benchmark_tag(root: Path, tag: str | None = None, *, use_env: bool = True) -> str:
    version = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]
    default = "benchmark-v" + version["version"]
    selected = (
        tag
        if tag is not None
        else (os.environ.get("SC_BENCHMARK_TAG", default) if use_env else default)
    )
    if not re.fullmatch(re.escape(default) + r"(?:-rc\.[0-9]+)?", selected):
        raise ValueError(f"benchmark tag must be {default} or {default}-rc.N")
    return selected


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
