#!/usr/bin/env python3
"""Publish a report and JSON twin from an already measured SQLite campaign."""

import argparse
import json
import re
import tomllib
from pathlib import Path
from evidence import load, render, validate

ROOT = Path(__file__).resolve().parents[3]
REPORTS = ROOT / "site/reports/benchmark-sqlite"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "campaign", type=Path, help="raw docs/benchmarks/phase-h/.../campaign.json"
    )
    args = parser.parse_args()
    path = args.campaign.resolve()
    path.relative_to((ROOT / "docs/benchmarks/phase-h/sqlite-write-results").resolve())
    payload = load(path)
    payload["git_sha"] = payload["commits"]["sc-runtime"]
    payload["benchmark_tag"] = (
        "benchmark-v"
        + tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"][
            "version"
        ]
    )
    payload["raw_campaign"] = str(path.relative_to(ROOT))
    payload["raw_samples"] = str((path.parent / "samples.jsonl").relative_to(ROOT))
    payload["status"] = "PASS"
    payload["report_html"] = f"{path.parent.name}.html"
    if not (path.parent / "samples.jsonl").is_file():
        raise ValueError("raw samples.jsonl is required")
    summary = validate(payload, payload["git_sha"])
    name = path.parent.name
    if not re.fullmatch(r"\d{8}T\d{6}Z-rand-m5", name):
        raise ValueError("campaign directory must identify the controlled host")
    REPORTS.mkdir(parents=True, exist_ok=True)
    twin = REPORTS / f"{name}.campaign.json"
    encoded = json.dumps(payload, indent=2) + "\n"
    html_path = REPORTS / f"{name}.html"
    html = render(payload, summary)
    if twin.exists() or html_path.exists():
        if (
            not twin.is_file()
            or not html_path.is_file()
            or twin.read_text(encoding="utf-8") != encoded
            or html_path.read_text(encoding="utf-8") != html
        ):
            raise ValueError(f"refusing to overwrite existing evidence {twin}")
    else:
        twin.write_text(encoded, encoding="utf-8")
        html_path.write_text(html, encoding="utf-8")
    links = "".join(
        f'<li><a href="{p.name.replace(".campaign.json", ".html")}">{p.name}</a></li>'
        for p in sorted(REPORTS.glob("*.campaign.json"), reverse=True)
    )
    (REPORTS / "index.html").write_text(
        f'<!doctype html>\n<html lang="en"><meta charset="utf-8"><title>SQLite benchmarks</title><h1>SQLite benchmarks</h1><ul>{links}</ul></html>\n',
        encoding="utf-8",
    )
    documentation = ROOT / "docs/benchmarks/phase-h/sqlite-write.md"
    documentation.write_text(
        f"# Phase H SQLite write benchmark\n\nSource: `{payload['git_sha']}`. Reference: atm-core `{payload['commits']['atm-core']}`.\n\nWrite median: {summary['write']['sc-runtime']:.2f} rows/s; reference: {summary['write']['atm-core']:.2f} rows/s. Transaction median: {summary['transaction']['sc-runtime']:.2f} rows/s; reference: {summary['transaction']['atm-core']:.2f} rows/s.\n\nZero errors and admitted = completed = persisted for all samples. Raw campaign: [{name}/campaign.json](sqlite-write-results/{name}/campaign.json); [samples](sqlite-write-results/{name}/samples.jsonl).\n",
        encoding="utf-8",
    )
    print(
        f"retained {twin.relative_to(ROOT)} and its HTML twin; commit with the raw campaign and samples"
    )


if __name__ == "__main__":
    main()
