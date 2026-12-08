#!/usr/bin/env python3
"""Render the public benchmark overview with the copied sc-compose XHTML pattern."""

import json
from pathlib import Path

from hook.campaign import render_campaign_html
from reporting import render, render_monty
from sqlite.evidence import render as render_sqlite

ROOT = Path(__file__).resolve().parents[2]


def main():
    rows = []
    for suite, title in (
        ("sqlite", "SQLite paired storage"),
        ("hook", "Cron hooks"),
        ("monty", "Historical Monty compose"),
    ):
        directory = ROOT / "site/reports" / ("benchmark-" + suite)
        for path in sorted(directory.glob("*.summary.json"), reverse=True):
            payload = json.loads(path.read_text())
            page = (
                render_sqlite(payload)
                if suite == "sqlite"
                else render_campaign_html(payload)
                if suite == "hook"
                else render_monty(payload)
            )
            (directory / payload["report_html"]).write_text(page)
            if suite == "sqlite":
                values = "; ".join(
                    f"{case}: {row['sides']['sc-runtime']['median']:,.2f} vs reference {row['sides']['atm-core']['median']:,.2f} rows/s"
                    for case, row in payload["cases"].items()
                )
            elif suite == "hook":
                values = "; ".join(
                    f"{c['kind']}: cold median/p99 {c['cold_median_ms']:.4f}/{c['cold_p99_ms']:.4f}, warm {c['warm_median_ms']:.4f}/{c['warm_p99_ms']:.4f} ms"
                    for c in payload["cases"]
                )
            else:
                values = "; ".join(
                    f"{c['id']}: {c.get('ms_per_run')} ms/run" for c in payload["cases"]
                )
            rows.append(
                {
                    "case_id": f"{title} / {payload['campaign_id']}",
                    "description": values,
                    "outcome": payload["status"],
                    "href": "../benchmark-" + suite + "/" + payload["report_html"],
                }
            )
    page = render(
        "sc-runtime benchmark results",
        "VALUES",
        rows,
        {
            "Suites": "SQLite paired storage; Cron hooks (Monty, Python, process); historical Monty compose.",
            "Audit": "Each linked report shows its recorded branch, full source commit, benchmark tag, host, toolchain and timestamps. Missing historical provenance is marked unavailable.",
            "Gate": "Producer-computed values only. No raw-sample recomputation by the gate; source freshness is still required for release.",
        },
        description="All retained benchmark suites. SQLite floors: 140,000 write and 24,000 transaction rows/s plus the reference median. Hooks report latency only.",
    )
    destination = ROOT / "site/reports/benchmarks/index.html"
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(page)


if __name__ == "__main__":
    main()
