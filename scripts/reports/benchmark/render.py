#!/usr/bin/env python3
"""Render the same page JSON through each layout; inline assets for file review."""

import json
import sys
import tomllib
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
    build_pages(ROOT, annotate(reports), config)
    index = BASE / "pages/index.json"
    render(TEMPLATES / "c.html.j2", index, BASE / "index.html")
    for report in reports:
        data = (
            BASE
            / "data"
            / report["provenance"]["benchmark"]
            / (
                report["provenance"]["campaign_id"]
                + f"-report-{report['revision']}.json"
            )
        )
        if "ui" not in report or report["release"] == "unavailable":
            continue
        target = BASE / (
            report["provenance"]["benchmark"]
            + "-"
            + report["provenance"]["campaign_id"]
            + ".html"
        )
        render(TEMPLATES / "c.html.j2", data, target)
    print(f"Rendered {len(reports)} campaign reports and index")


if __name__ == "__main__":
    main()
