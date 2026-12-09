#!/usr/bin/env python3
"""Render the same page JSON through each layout; inline assets for file review."""

import json
import sys
import tomllib
from pathlib import Path
import subprocess
import tempfile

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
    sys.path.insert(0, str(ROOT / "scripts/benchmark"))
    from report_data import annotate
    from pages import build_pages

    latest = {}
    for path in sorted((BASE / "data").glob("*/*-report-*.json")):
        report = json.loads(path.read_text())
        key = (report["provenance"]["benchmark"], report["provenance"]["campaign_id"])
        if key not in latest or report["revision"] > latest[key]["revision"]:
            latest[key] = report
    reports = list(latest.values())
    config = tomllib.loads((ROOT / "release/benchmark-report.toml").read_text())
    projected_pages = build_pages(ROOT, annotate(reports), config)
    index = BASE / "pages/index.json"
    render(TEMPLATES / "c.html.j2", index, BASE / "index.html")
    with tempfile.TemporaryDirectory() as directory:
        for name, page in projected_pages.items():
            data = Path(directory) / (name + ".json")
            data.write_text(json.dumps(page, indent=2, allow_nan=False) + "\n")
            render(TEMPLATES / "c.html.j2", data, BASE / (name + ".html"))
    for target in sorted((BASE / "preview").glob("*/*.html")):
        data = BASE / "pages" / (target.stem + ".json")
        render(TEMPLATES / (target.parent.name + ".html.j2"), data, target)
    print(f"Rendered {len(reports)} campaign reports and index")


if __name__ == "__main__":
    main()
