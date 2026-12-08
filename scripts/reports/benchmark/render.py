#!/usr/bin/env python3
"""Render the same page JSON through each layout; inline assets for file review."""

import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[3]
BASE = ROOT / "site/reports/benchmark"
TEMPLATES = ROOT / "scripts/reports/benchmark/templates"
ASSETS = BASE / "assets"


def render(template, data, target):
    target.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [
            "sc-compose",
            "render",
            "--root",
            str(ROOT),
            "--file",
            str(template),
            "--var-file",
            str(data),
            "--output",
            str(target),
        ],
        cwd=ROOT,
        check=True,
    )
    text = target.read_text()
    for token, name in (
        ("@@BENCHMARK_CSS@@", "report.css"),
        ("@@ECHARTS_JS@@", "echarts-5.6.0.min.js"),
        ("@@BENCHMARK_JS@@", "report.js"),
    ):
        text = text.replace(token, (ASSETS / name).read_text())
    target.write_text(text)


def main():
    paths = sorted((BASE / "pages").glob("*.json"))
    for variant in ("a", "b", "c"):
        for data in paths:
            render(
                TEMPLATES / (variant + ".html.j2"),
                data,
                BASE / "preview" / variant / (data.stem + ".html"),
            )
    for data in paths:
        render(TEMPLATES / "c.html.j2", data, BASE / (data.stem + ".html"))
    print(f"Rendered {len(paths)} complete pages in each of three layouts")


if __name__ == "__main__":
    main()
