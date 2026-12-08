#!/usr/bin/env python3
"""Regenerate report panels and complete pages with sc-compose; no output gate."""

import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[3]
TEMPLATES = ROOT / "scripts/reports/benchmark/templates"
SITE = ROOT / "site/benchmarks"


def render(template, data, target, **variables):
    target.parent.mkdir(parents=True, exist_ok=True)
    command = [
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
    ]
    for key, value in variables.items():
        command += ["--var", key + "=" + str(value)]
    subprocess.run(command, cwd=ROOT, check=True)


def main():
    paths = sorted(SITE.glob("*/*.json"))
    reports = []
    for path in paths:
        report = json.loads(path.read_text())
        if report.get("schema") != "sc-bench-report/1":
            continue
        report["data_path"] = str(path.relative_to(SITE))
        report["page_path"] = str(path.with_suffix(".html").relative_to(SITE))
        reports.append(report)
        render(TEMPLATES / "panel.xhtml.j2", path, path.with_suffix(".xhtml"))
        render(
            TEMPLATES / "b.html.j2",
            path,
            path.with_suffix(".html"),
            asset_prefix="../assets/",
            link_prefix="../",
            data_filename=path.name,
        )
    index = SITE / "index.json"
    index.write_text(json.dumps({"reports": reports}, indent=2, allow_nan=False) + "\n")
    for variant in ("a", "b", "c"):
        render(
            TEMPLATES / (variant + ".html.j2"),
            index,
            SITE / "preview" / variant / "index.html",
            asset_prefix="../../assets/",
            link_prefix="../../",
        )
    render(
        TEMPLATES / "b.html.j2",
        index,
        SITE / "index.html",
        asset_prefix="assets/",
        link_prefix="",
    )
    print(f"Rendered {len(reports)} panels/reports and three complete index variants")


if __name__ == "__main__":
    main()
