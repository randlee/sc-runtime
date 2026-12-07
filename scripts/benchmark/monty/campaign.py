#!/usr/bin/env python3
"""Historical Monty report validation and rendering; not an active runner."""

from __future__ import annotations

import html
import json
import sys
from pathlib import Path

_BENCH = Path(__file__).resolve().parent.parent
if str(_BENCH) not in sys.path:
    sys.path.insert(0, str(_BENCH))
from render_report import (  # noqa: E402
    ReportError,
    example_blocks_html,
    require_examples,
    render_campaign_html,
)

__all__ = ["render_campaign_html"]

SUBSYSTEM_DIR = Path(__file__).resolve().parent
ROOT = SUBSYSTEM_DIR.parents[2]
REPORT_DIR = ROOT / "site" / "reports" / "benchmark-monty"
BASELINES_PATH = SUBSYSTEM_DIR / "baselines.json"
HARNESS_HTML_NAME = "sc-compose-hook-comparison.report.html"
HARNESS_JSON_NAME = "sc-compose-hook-comparison.report.json"
HARNESS_SCHEMA = "sc-runtime/benchmark-monty-harness/v1"
CAMPAIGN_SCHEMA = "sc-runtime/benchmark-monty-campaign/v1"
BASELINE_SCHEMA = "sc-runtime/benchmark-monty-baselines/v1"


class CampaignError(Exception):
    """The campaign could not be measured or published."""


def load_json(path: Path) -> dict:
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as exc:
        raise CampaignError(f"{path}: invalid JSON") from exc
    if not isinstance(payload, dict):
        raise CampaignError(f"{path}: JSON root must be an object")
    return payload


def load_baselines() -> dict:
    path = BASELINES_PATH
    payload = load_json(path)
    if payload.get("schema") != BASELINE_SCHEMA:
        raise CampaignError(f"{path}: schema must be {BASELINE_SCHEMA}")
    cases = payload.get("cases")
    if not isinstance(cases, dict):
        raise CampaignError(f"{path}: cases must be an object")
    return payload


def floor_for(baselines: dict, case_id: str) -> float | None:
    spec = baselines.get("cases", {}).get(case_id)
    if not isinstance(spec, dict):
        return None
    floor = spec.get("max_ms_per_run")
    if floor is None:
        return None
    if isinstance(floor, bool) or not isinstance(floor, (int, float)):
        raise CampaignError(
            f"baseline {case_id}: max_ms_per_run must be a number or null"
        )
    return float(floor)


def case_status(case: dict, floor: float | None) -> str:
    if case.get("skipped"):
        return "SKIPPED"
    ms = case.get("ms_per_run")
    if not isinstance(ms, (int, float)) or isinstance(ms, bool):
        return "INCOMPLETE"
    if floor is None:
        return "MEASURED"
    if float(ms) > floor:
        return "FAIL"
    return "PASS"


def campaign_status(cases: list[dict]) -> str:
    statuses = [str(case.get("status")) for case in cases]
    measured = [status for status in statuses if status != "SKIPPED"]
    if not measured or any(status == "INCOMPLETE" for status in measured):
        if not any(status in {"PASS", "MEASURED", "FAIL"} for status in statuses):
            return "INCOMPLETE"
    if "FAIL" in statuses:
        return "FAIL"
    if "INCOMPLETE" in statuses:
        return "INCOMPLETE"
    if "MEASURED" in statuses:
        return "MEASURED"
    if measured and all(status == "PASS" for status in measured):
        return "PASS"
    return "INCOMPLETE"


def annotate_cases(harness_cases: list, baselines: dict) -> list[dict]:
    annotated: list[dict] = []
    for case in harness_cases:
        if not isinstance(case, dict) or not isinstance(case.get("id"), str):
            raise CampaignError("harness case is missing a string id")
        floor = floor_for(baselines, case["id"])
        annotated.append(
            {**case, "max_ms_per_run": floor, "status": case_status(case, floor)}
        )
    return annotated


def assert_examples(payload: dict, *, label: str) -> None:
    try:
        require_examples(payload, label=label)
    except ReportError as exc:
        raise CampaignError(str(exc)) from exc


def require_production_resume_loop(examples: dict) -> None:
    """The published resume loop is the production ``execute_feed_with_compose_program`` excerpt.

    The lab ``feed_start`` harness stays a separate constant. Packaging
    rejects a resume loop that is not labelled as the production path.
    """
    resume = examples.get("resume_loop")
    if not isinstance(resume, str):
        raise CampaignError(
            "examples.resume_loop must be the production "
            "execute_feed_with_compose_program excerpt"
        )
    lowered = resume.lower()
    if "production" not in lowered:
        raise CampaignError(
            "examples.resume_loop must be labelled as the production path "
            "(keep the lab feed_start loop separate)"
        )
    if not any(
        name in lowered
        for name in (
            "execute_feed_with_compose_program",
            "execute_feed_with_logger",
            "drive_feed",
        )
    ):
        raise CampaignError(
            "examples.resume_loop must name execute_feed_with_compose_program or drive_feed "
            "(cfg(test) execute_feed is not the production path)"
        )
    if (
        not any(
            name in lowered
            for name in (
                "execute_feed_with_compose_program",
                "execute_feed_with_logger",
            )
        )
        and "execute_feed" in lowered
    ):
        raise CampaignError(
            "examples.resume_loop must not label production as execute_feed only; "
            "name execute_feed_with_compose_program or drive_feed"
        )


def floor_table(baselines: dict) -> str:
    rows: list[str] = []
    cases = baselines.get("cases")
    if isinstance(cases, dict):
        for case_id in sorted(cases):
            spec = cases[case_id]
            floor = spec.get("max_ms_per_run") if isinstance(spec, dict) else None
            shown = "none" if floor is None else html.escape(str(floor))
            rows.append(
                f"<tr><td><code>{html.escape(str(case_id))}</code></td><td>{shown}</td></tr>"
            )
    if not rows:
        rows.append('<tr><td colspan="2" class="muted">No floors configured.</td></tr>')
    return "\n".join(rows)


def campaign_examples_html(campaigns: list[dict]) -> str:
    blocks: list[str] = []
    for campaign in campaigns:
        examples = campaign.get("examples")
        if not isinstance(examples, dict):
            continue
        try:
            rendered = example_blocks_html(examples)
        except ReportError:
            continue
        campaign_id = html.escape(str(campaign.get("campaign_id", "campaign")))
        blocks.append(f"<h3>{campaign_id}</h3>\n{rendered}")
    if not blocks:
        return '<p class="muted">No campaign code examples yet.</p>'
    return "\n".join(blocks)


def render_index(campaigns: list[dict], baselines: dict) -> str:
    rows: list[str] = []
    if not campaigns:
        rows.append(
            '<tr><td colspan="6" class="muted">No published campaigns yet.</td></tr>'
        )
    for campaign in campaigns:
        campaign_id = html.escape(str(campaign["campaign_id"]))
        report = html.escape(str(campaign["report_html"]))
        json_name = html.escape(f"{campaign['campaign_id']}.campaign.json")
        rustc = html.escape(str(campaign.get("rustc", "")))
        rows.append(
            "<tr>"
            f'<td><a href="{json_name}">{campaign_id}</a></td>'
            f"<td>{html.escape(str(campaign['host']))}</td>"
            f"<td><code>{html.escape(str(campaign['git_sha'])[:12])}</code></td>"
            f"<td>{html.escape(str(campaign['status']))}</td>"
            f"<td>{rustc}</td>"
            f'<td><a href="{report}">{report}</a></td>'
            "</tr>"
        )
    body = "\n".join(rows)
    floors = floor_table(baselines)
    examples = campaign_examples_html(campaigns)
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>sc-runtime · Monty benchmark reports</title>
  <style>
    body {{ font: 16px system-ui, sans-serif; max-width: 52rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.6; }}
    nav a {{ margin-right: 1rem; }}
    table {{ border-collapse: collapse; width: 100%; margin-top: 1rem; }}
    th, td {{ border: 1px solid #cbd5e1; padding: 0.45rem; text-align: left; vertical-align: top; }}
    .muted {{ color: #64748b; }}
    pre {{ background: #f8fafc; border: 1px solid #cbd5e1; border-radius: 6px; padding: 0.75rem; overflow-x: auto; }}
    code {{ font-family: ui-monospace, Menlo, monospace; font-size: 0.85em; }}
  </style>
</head>
<body>
  <nav>
    <a href="../../">sc-runtime site</a>
    <a href="../../announcements/">Announcements</a>
  </nav>
  <h1>Monty compose hook benchmarks</h1>
  <p class="muted">
    Campaigns compare Python hooks with the Monty lab path. Run and publish
    via <code>.claude/skills/benchmark-run/SKILL.md</code>. This page is
    regenerated from <code>*.campaign.json</code>.
  </p>
  <h2>Campaigns</h2>
  <table>
    <thead><tr><th>Campaign</th><th>Host</th><th>Git</th><th>Status</th><th>rustc</th><th>Report</th></tr></thead>
    <tbody>
{body}
    </tbody>
  </table>
  <h2>Baseline floors</h2>
  <p class="muted">From <code>scripts/benchmark/monty/baselines.json</code>. <code>none</code> means the case is measured and does not fail the campaign.</p>
  <table>
    <thead><tr><th>Case</th><th>max_ms_per_run</th></tr></thead>
    <tbody>
{floors}
    </tbody>
  </table>
  <h2>Code examples</h2>
  <p class="muted">Copied from each campaign JSON (<code>examples.hook_source</code>, <code>examples.resume_loop</code>, <code>examples.cli_argv</code>).</p>
{examples}
</body>
</html>
"""


def load_campaigns(report_dir: Path) -> list[dict]:
    campaigns: list[dict] = []
    for path in sorted(report_dir.glob("*.campaign.json")):
        payload = load_json(path)
        if payload.get("schema") != CAMPAIGN_SCHEMA:
            raise CampaignError(f"{path}: schema must be {CAMPAIGN_SCHEMA}")
        for key in ("campaign_id", "host", "git_sha", "utc", "status", "report_html"):
            if not isinstance(payload.get(key), str) or not payload[key]:
                raise CampaignError(f"{path}: missing {key}")
        expected = f"{payload['campaign_id']}.campaign.json"
        if path.name != expected:
            raise CampaignError(f"{path}: filename must be {expected}")
        html_path = report_dir / payload["report_html"]
        if not html_path.is_file():
            raise CampaignError(f"{path}: missing report {html_path.name}")
        campaigns.append(payload)
    campaigns.sort(key=lambda item: (item["utc"], item["campaign_id"]), reverse=True)
    return campaigns


def check_index(report_dir: Path) -> None:
    baselines = load_baselines()
    campaigns = load_campaigns(report_dir)
    for campaign in campaigns:
        assert_examples(campaign, label=str(campaign.get("campaign_id", "campaign")))
    expected = render_index(campaigns, baselines)
    path = report_dir / "index.html"
    actual = path.read_text(encoding="utf-8") if path.is_file() else ""
    if actual != expected:
        raise CampaignError(f"{path} is stale; regenerate with --index-only")


def validate_gate(payload: dict) -> None:
    assert_examples(payload, label="gate")
    examples = payload.get("examples")
    require_production_resume_loop(examples if isinstance(examples, dict) else {})
    cases = {
        case["id"]: case for case in payload.get("cases", []) if isinstance(case, dict)
    }
    bridge = cases.get("production_bridge")
    if bridge is None or bridge.get("skipped"):
        raise CampaignError("gate requires production_bridge to run (not skipped)")
    status = str(payload.get("status"))
    if status in {"FAIL", "INCOMPLETE", "SKIPPED"}:
        raise CampaignError(f"gate rejected campaign status {status}")


if __name__ == "__main__":
    print(
        "Monty-only runner retired; use `just --justfile scripts/benchmark/justfile benchmark hook`. Historical report verification remains available through check_release_evidence.py --historical-monty.",
        file=sys.stderr,
    )
    raise SystemExit(1)
