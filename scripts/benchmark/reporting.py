"""Render benchmark values with sc-compose's actual two-template XHTML pattern.

Adapted from sc-compose c4dd08c1ac35514102ed80c519819aac051e6e08:
.claude/skills/html-report/templates/fuzz-run-agent.xhtml.j2 and
fuzz-run-report.html.j2. Only benchmark content/labels are adapted.
"""

import json
import html
import subprocess
import sys
import tempfile
from pathlib import Path

TEMPLATES = Path(__file__).resolve().parent / "templates"


def compose(arguments, cwd):
    result = subprocess.run(
        ["sc-compose", "render", *arguments],
        stdout=subprocess.PIPE,
        text=True,
        cwd=cwd,
        check=False,
    )
    if result.returncode:
        print(result.stdout, file=sys.stderr)
        result.check_returncode()


def render(
    title: str,
    status: str,
    rows: list[dict],
    provenance: dict,
    *,
    samples="unavailable",
    errors="unavailable",
    description="Summary values only.",
    templates: Path = TEMPLATES,
    summary: dict | None = None,
) -> str:
    context = "\n".join(
        f"{key}: {value if value is not None else 'unavailable'}"
        for key, value in provenance.items()
    )
    agent = {
        "session_id": provenance.get("Campaign", title),
        "agent_id": title,
        "worker_correlation_id": provenance.get("Host") or "historical",
        "fuzz_run_description": description,
        "classification": status.lower(),
        "copy_json": json.dumps(
            summary
            if summary is not None
            else {"values": rows, "provenance": provenance}
        ),
        "iterations": samples if samples is not None else "unavailable",
        "passed": errors if errors is not None else "unavailable",
        "result": status,
        "test_inputs": rows,
        "context_text": context,
        "findings": [],
    }
    with tempfile.TemporaryDirectory(prefix="benchmark-report-") as directory:
        path = Path(directory)
        variables = path / "variables.json"
        panel = path / "panel.xhtml"
        variables.write_text(json.dumps({"agent": agent}))
        compose(
            [
                "--file",
                str(templates / "benchmark-panel.xhtml.j2"),
                "--var-file",
                str(variables),
                "--output",
                str(panel),
            ],
            templates.parents[2],
        )
        shell = {
            "title": title,
            "subtitle": description,
            "generated_at": None,
            "source_label": provenance.get("Source commit"),
            "status": status,
            "summary_intro_html": "<p>Producer-computed summary values. Raw measurements are not retained in Git or recomputed by the gate.</p>",
            "rows": [
                {
                    "label": title,
                    "iterations": samples,
                    "pass": errors,
                    "result": status,
                }
            ],
            "sections": [panel.read_text()],
            "metadata_rows": [],
            "footer_html": (
                '<p><a href="'
                + html.escape(summary["report_html"].replace(".html", ".json"))
                + '">Full-precision summary JSON</a></p>'
                if summary is not None
                else None
            ),
        }
        variables.write_text(json.dumps(shell))
        page = path / "report.html"
        compose(
            [
                "--file",
                str(templates / "benchmark-report.html.j2"),
                "--var-file",
                str(variables),
                "--output",
                str(page),
            ],
            templates.parents[2],
        )
        return page.read_text()


def provenance(payload: dict) -> dict:
    result = {
        "Campaign": payload.get("campaign_id"),
        "Source branch": payload.get("source_branch"),
        "Source commit": payload.get("git_sha"),
        "Benchmark tag": payload.get("benchmark_tag"),
        "Host": payload.get("host"),
        "Toolchain": payload.get("rustc"),
        "Start UTC": payload.get("start_utc") or payload.get("utc"),
        "End UTC": payload.get("end_utc"),
        "Reference commit": payload.get("reference_commit"),
        "Qualified reference SHA256": payload.get("reference_sha256"),
        "Observed contention": payload.get("contention"),
    }
    if payload.get("error"):
        result["Failure"] = payload["error"]
    return result


def render_monty(payload):
    rows = [
        {
            "case_id": c["id"],
            "description": f"{c.get('ms_per_run')} ms/run; iterations {c.get('timed_iters')}; configured limit {c.get('max_ms_per_run')}; skipped {c.get('skipped')}; {c.get('skip_reason') or ''}",
            "outcome": c.get("status", payload["status"]),
        }
        for c in payload["cases"]
    ]
    return render(
        "Historical Monty compose benchmark",
        payload["status"],
        rows,
        provenance(payload),
        samples=sum(c.get("timed_iters", 0) for c in payload["cases"]),
        description="Historical Monty compose suite; missing branch/tag provenance is unavailable, not inferred.",
        summary=payload,
    )
