#!/usr/bin/env python3
"""Run the sc-cron dispatch benchmark and package it into site/reports/benchmark-cron/.

The harness (``crates/sc-cron/tests/dispatch_bench.rs``) writes
``dispatch.report.json`` under ``target/sc-cron-dispatch-bench/`` (or
``$CARGO_TARGET_DIR/sc-cron-dispatch-bench``). This script packages that JSON
into an immutable campaign, renders its HTML and regenerates ``index.html``
from every ``*.campaign.json``. Default CI does not invoke it.

Timings are authoritative only from the controlled host ``atmbench@rand-m5``
(ADR-RUN-0015). ``--record-baseline`` writes ``baselines.json`` and refuses a
campaign from any other user or host, or from source that differs from the
pinned baseline revision outside the harness paths.

Campaign JSON schema: ``sc-runtime/benchmark-cron-campaign/v1``.
Harness JSON schema: ``sc-runtime/benchmark-cron-harness/v1``.
"""

from __future__ import annotations

import argparse
import html
import json
import os
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

_BENCH = Path(__file__).resolve().parent.parent
if str(_BENCH) not in sys.path:
    sys.path.insert(0, str(_BENCH))
from check_gate import (GateHostError, allowed_gate_hosts, assert_controlled_identity,  # noqa: E402
                        assert_gate_host, current_identity)

SUBSYSTEM_DIR = Path(__file__).resolve().parent
ROOT = SUBSYSTEM_DIR.parents[2]
REPORT_DIR = ROOT / "site" / "reports" / "benchmark-cron"
BASELINES_PATH = SUBSYSTEM_DIR / "baselines.json"
HARNESS = "crates/sc-cron/tests/dispatch_bench.rs"
HARNESS_JSON = Path("sc-cron-dispatch-bench") / "dispatch.report.json"
HARNESS_SCHEMA = "sc-runtime/benchmark-cron-harness/v1"
CAMPAIGN_SCHEMA = "sc-runtime/benchmark-cron-campaign/v1"
BASELINE_SCHEMA = "sc-runtime/benchmark-cron-baselines/v1"
CASE_IDS = ("dispatch_due_1", "dispatch_due_100", "dispatch_due_1000")
CONTROLLED_USER = "atmbench"
RUSTC_VERSION = "1.98.1"
# Paths that may differ from the baseline revision without changing what is measured.
HARNESS_PATHS = (
    HARNESS,
    "scripts/benchmark/cron/",
    "site/reports/benchmark-cron/",
    "docs/sc-cron/benchmark-dispatch.md",
)


class CampaignError(Exception):
    """The campaign could not be measured, packaged or published."""


def run(cmd: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True, check=False)


def git(*args: str) -> str:
    completed = run(["git", *args])
    if completed.returncode != 0:
        raise CampaignError(completed.stderr.strip() or f"git {' '.join(args)} failed")
    return completed.stdout


def load_json(path: Path) -> dict:
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as exc:
        raise CampaignError(f"{path}: invalid JSON") from exc
    if not isinstance(payload, dict):
        raise CampaignError(f"{path}: JSON root must be an object")
    return payload


def is_number(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def load_baselines(path: Path = BASELINES_PATH) -> dict:
    payload = load_json(path)
    if payload.get("schema") != BASELINE_SCHEMA:
        raise CampaignError(f"{path}: schema must be {BASELINE_SCHEMA}")
    if not isinstance(payload.get("sha"), str) or not payload["sha"]:
        raise CampaignError(f"{path}: sha must name the baseline revision")
    cases = payload.get("cases")
    if not isinstance(cases, dict) or set(cases) != set(CASE_IDS):
        raise CampaignError(f"{path}: cases must be exactly {', '.join(CASE_IDS)}")
    for case_id, spec in cases.items():
        for key in ("baseline_median_ms_per_run", "max_ms_per_run"):
            value = spec.get(key) if isinstance(spec, dict) else False
            if value is not None and not is_number(value):
                raise CampaignError(f"{path}: {case_id}.{key} must be a number or null")
    return payload


def source_state(baseline_sha: str) -> dict:
    """Say whether this checkout measures the baseline revision's product source."""
    full = git("rev-parse", "--verify", f"{baseline_sha}^{{commit}}").strip()
    changed = [line for line in git("diff", "--name-only", full, "HEAD").splitlines() if line]
    other = [path for path in changed if not path.startswith(HARNESS_PATHS)]
    dirty = bool(git("status", "--porcelain", "--untracked-files=no").strip())
    return {
        "baseline_sha": full,
        "equivalent": not other and not dirty,
        "dirty": dirty,
        "paths_outside_harness": other[:50],
    }


def cargo_prefix() -> tuple[list[str], str]:
    for channel in (RUSTC_VERSION, RUSTC_VERSION.rsplit(".", 1)[0]):
        completed = run(["rustup", "run", channel, "rustc", "--version"])
        version = completed.stdout.strip()
        if completed.returncode == 0 and version.startswith(f"rustc {RUSTC_VERSION}"):
            return ["rustup", "run", channel, "cargo"], version
    raise CampaignError(
        f"Rust {RUSTC_VERSION} is required. Install it with `rustup toolchain install {RUSTC_VERSION}`."
    )


def harness_json_path() -> Path:
    override = os.environ.get("CARGO_TARGET_DIR")
    return (Path(override) if override else ROOT / "target") / HARNESS_JSON


def run_bench() -> str:
    cargo, rustc_version = cargo_prefix()
    path = harness_json_path()
    if path.exists():
        path.unlink()  # A stale file must never be packaged as this run's result.
    env = os.environ.copy()
    env["SC_CRON_BENCH"] = "1"
    completed = subprocess.run(
        [*cargo, "test", "-p", "sc-cron", "--release", "--test", "dispatch_bench",
         "--", "--ignored", "--nocapture", "bench_dispatch_run_due"],
        cwd=ROOT, env=env, check=False,
    )
    if completed.returncode != 0:
        raise CampaignError(f"dispatch_bench exited {completed.returncode} before a campaign was written")
    if not path.is_file():
        raise CampaignError(f"benchmark finished without {path}; not publishing a campaign")
    return rustc_version


def case_status(case: dict, floor: float | None) -> str:
    measured = case.get("median_ms_per_run")
    if not is_number(measured) or measured <= 0:
        return "INCOMPLETE"
    if floor is None:
        return "MEASURED"
    return "FAIL" if float(measured) > floor else "PASS"


def campaign_status(cases: list[dict]) -> str:
    statuses = {str(case.get("status")) for case in cases}
    if {case.get("id") for case in cases} != set(CASE_IDS) or "INCOMPLETE" in statuses:
        return "INCOMPLETE"
    for status in ("FAIL", "MEASURED"):
        if status in statuses:
            return status
    return "PASS"


def annotate_cases(raw_cases: object, baselines: dict) -> list[dict]:
    if not isinstance(raw_cases, list) or not raw_cases:
        raise CampaignError("harness JSON has no cases")
    annotated = []
    for case in raw_cases:
        if not isinstance(case, dict) or case.get("id") not in CASE_IDS:
            raise CampaignError("harness case has an unknown or missing id")
        spec = baselines["cases"][case["id"]]
        floor = spec.get("max_ms_per_run")
        annotated.append({
            **case,
            "baseline_median_ms_per_run": spec.get("baseline_median_ms_per_run"),
            "max_ms_per_run": floor,
            "status": case_status(case, None if floor is None else float(floor)),
        })
    return annotated


def fmt(value: object) -> str:
    return f"{value:.6f}" if is_number(value) else "not measured"


def esc(value: object) -> str:
    return html.escape(str(value))


PAGE = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
body {{ font: 16px system-ui, sans-serif; max-width: 64rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.6; }}
table {{ border-collapse: collapse; width: 100%; margin-top: 1rem; }}
th, td {{ border: 1px solid #cbd5e1; padding: 0.45rem; text-align: left; vertical-align: top; }}
.muted {{ color: #64748b; }}
code {{ font-family: ui-monospace, Menlo, monospace; font-size: 0.85em; }}
dd {{ overflow-wrap: anywhere; }}
</style>
</head>
<body>
{body}
</body>
</html>
"""


def render_campaign_html(campaign: dict) -> str:
    """Render the published report from the campaign JSON only."""
    source = campaign["source"]
    meta = "\n".join(
        f"<dt>{esc(key)}</dt><dd><code>{esc(campaign.get(key))}</code></dd>"
        for key in ("campaign_id", "utc", "host", "user", "git_sha", "rustc",
                    "cargo_profile", "harness", "runtime")
    )
    inputs = "\n".join(
        f"<dt>{esc(key)}</dt><dd>{esc(value)}</dd>" for key, value in sorted(campaign["inputs"].items())
    )
    rows = []
    for case in campaign["cases"]:
        calls = ", ".join(f"{esc(k)} {esc(v)}" for k, v in sorted(case.get("store_calls_per_run", {}).items()))
        floor = case.get("max_ms_per_run")
        rows.append(
            f'<tr id="{esc(case["id"])}"><td><code>{esc(case["id"])}</code><br>{esc(case.get("label", ""))}</td>'
            f"<td>{fmt(case.get('median_ms_per_run'))}</td><td>{fmt(case.get('ms_per_run'))}</td>"
            f"<td>{fmt(case.get('min_ms_per_run'))}</td><td>{fmt(case.get('max_ms_per_run_observed'))}</td>"
            f"<td>{esc(case.get('timed_iters'))} + {esc(case.get('warmup_iters'))} warmup</td>"
            f"<td>{fmt(case.get('baseline_median_ms_per_run'))}</td>"
            f"<td>{'none' if floor is None else fmt(floor)}</td><td>{esc(case.get('status'))}</td>"
            f"<td>{calls}</td></tr>"
        )
    body = f"""<h1>sc-cron dispatch benchmark</h1>
<h2>Campaign</h2>
<dl>
{meta}
<dt>baseline revision</dt><dd><code>{esc(source['baseline_sha'])}</code></dd>
<dt>measures the baseline revision's product source</dt><dd>{esc(source['equivalent'])}</dd>
</dl>
<p>Campaign status: <strong>{esc(campaign['status'])}</strong>. MEASURED means every case ran and at
least one case has no ceiling; it is not a pass. Timings are authoritative only from
<code>atmbench@rand-m5</code> (ADR-RUN-0015).</p>
<h2>Controlled inputs</h2>
<dl>
{inputs}
</dl>
<h2>Results (milliseconds per <code>run_due</code>)</h2>
<table>
<thead><tr><th>Case</th><th>Median</th><th>Mean</th><th>Min</th><th>Max</th><th>Iterations</th>
<th>Baseline median</th><th>Ceiling</th><th>Status</th><th>Store calls per run</th></tr></thead>
<tbody>
{chr(10).join(rows)}
</tbody>
</table>
<h2>Reproduce</h2>
<pre>just --justfile scripts/benchmark/justfile benchmark cron</pre>"""
    return PAGE.format(title=f"sc-runtime cron dispatch benchmark — {esc(campaign['campaign_id'])}", body=body)


def render_index(campaigns: list[dict], baselines: dict) -> str:
    rows = []
    for campaign in campaigns:
        cid = esc(campaign["campaign_id"])
        medians = ", ".join(
            f"{esc(case['id'])} {fmt(case.get('median_ms_per_run'))}" for case in campaign.get("cases", [])
        )
        rows.append(
            f'<tr><td><a href="{cid}.campaign.json">{cid}</a></td>'
            f"<td>{esc(campaign.get('user', ''))}@{esc(campaign['host'])}</td>"
            f"<td><code>{esc(campaign['git_sha'][:12])}</code></td><td>{esc(campaign['status'])}</td>"
            f'<td>{medians}</td><td><a href="{esc(campaign["report_html"])}">report</a></td></tr>'
        )
    if not rows:
        rows.append('<tr><td colspan="6" class="muted">No published campaigns yet.</td></tr>')
    base_rows = []
    for case_id in CASE_IDS:
        spec = baselines["cases"][case_id]
        floor = spec.get("max_ms_per_run")
        base_rows.append(
            f"<tr><td><code>{esc(case_id)}</code></td><td>{fmt(spec.get('baseline_median_ms_per_run'))}</td>"
            f"<td>{'none' if floor is None else fmt(floor)}</td></tr>"
        )
    measured_on = baselines.get("campaign_id") or "not measured yet"
    body = f"""<nav><a href="../../">sc-runtime site</a></nav>
<h1>sc-cron dispatch benchmarks</h1>
<p class="muted">Time of one <code>Scheduler::run_due</code> for 1, 100 and 1000 due rows over an
in-memory store double. Regenerated from <code>*.campaign.json</code>.</p>
<h2>Campaigns</h2>
<table>
<thead><tr><th>Campaign</th><th>Host</th><th>Git</th><th>Status</th><th>Median ms per run</th><th>Report</th></tr></thead>
<tbody>
{chr(10).join(rows)}
</tbody>
</table>
<h2>Baseline</h2>
<p class="muted">From <code>scripts/benchmark/cron/baselines.json</code>. Baseline revision
<code>{esc(baselines['sha'])}</code>; baseline campaign: {esc(measured_on)}.</p>
<table>
<thead><tr><th>Case</th><th>Baseline median ms per run</th><th>Ceiling ms per run</th></tr></thead>
<tbody>
{chr(10).join(base_rows)}
</tbody>
</table>"""
    return PAGE.format(title="sc-runtime · cron dispatch benchmark reports", body=body)


def load_campaigns(report_dir: Path) -> list[dict]:
    campaigns = []
    for path in sorted(report_dir.glob("*.campaign.json")):
        payload = load_json(path)
        if payload.get("schema") != CAMPAIGN_SCHEMA:
            raise CampaignError(f"{path}: schema must be {CAMPAIGN_SCHEMA}")
        for key in ("campaign_id", "host", "git_sha", "utc", "status", "report_html"):
            if not isinstance(payload.get(key), str) or not payload[key]:
                raise CampaignError(f"{path}: missing {key}")
        if path.name != f"{payload['campaign_id']}.campaign.json":
            raise CampaignError(f"{path}: filename must match campaign_id")
        if not (report_dir / payload["report_html"]).is_file():
            raise CampaignError(f"{path}: missing report {payload['report_html']}")
        campaigns.append(payload)
    campaigns.sort(key=lambda item: (item["utc"], item["campaign_id"]), reverse=True)
    return campaigns


def write_index(report_dir: Path, baselines: dict | None = None) -> None:
    report_dir.mkdir(parents=True, exist_ok=True)
    text = render_index(load_campaigns(report_dir), baselines or load_baselines())
    (report_dir / "index.html").write_text(text, encoding="utf-8")


def check_index(report_dir: Path, baselines: dict | None = None) -> None:
    expected = render_index(load_campaigns(report_dir), baselines or load_baselines())
    path = report_dir / "index.html"
    actual = path.read_text(encoding="utf-8") if path.is_file() else ""
    if actual != expected:
        raise CampaignError(f"{path} is stale; regenerate with --index-only")


def package_campaign(*, report_dir: Path, harness: dict, host: str, user: str, git_revision: str,
                     rustc_version: str, source: dict, baselines: dict,
                     when: datetime | None = None) -> dict:
    if harness.get("schema") != HARNESS_SCHEMA:
        raise CampaignError(f"harness schema must be {HARNESS_SCHEMA}")
    if not isinstance(harness.get("inputs"), dict):
        raise CampaignError("harness JSON has no inputs object")
    cases = annotate_cases(harness.get("cases"), baselines)
    when = (when or datetime.now(timezone.utc)).astimezone(timezone.utc)
    campaign_id = f"{when.strftime('%Y%m%dT%H%M%SZ')}-{host}"
    json_path = report_dir / f"{campaign_id}.campaign.json"
    html_path = report_dir / f"{campaign_id}.html"
    if json_path.exists() or html_path.exists():
        raise CampaignError(f"refusing to overwrite campaign {campaign_id}")
    payload = {
        "schema": CAMPAIGN_SCHEMA,
        "campaign_id": campaign_id,
        "host": host,
        "user": user,
        "git_sha": git_revision,
        "source": source,
        "rustc": rustc_version,
        "utc": when.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "status": campaign_status(cases),
        "report_html": html_path.name,
        "harness": HARNESS,
        "cargo_profile": harness.get("cargo_profile"),
        "runtime": harness.get("runtime"),
        "inputs": harness["inputs"],
        "cases": cases,
    }
    report_dir.mkdir(parents=True, exist_ok=True)
    html_path.write_text(render_campaign_html(payload), encoding="utf-8")
    json_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    write_index(report_dir, baselines)
    return payload


def run_campaign(report_dir: Path) -> dict:
    baselines = load_baselines()
    try:
        user, host = current_identity()
    except GateHostError as exc:
        raise CampaignError(str(exc)) from exc
    source = source_state(baselines["sha"])
    rustc_version = run_bench()
    return package_campaign(
        report_dir=report_dir,
        harness=load_json(harness_json_path()),
        host=host,
        user=user,
        git_revision=git("rev-parse", "HEAD").strip(),
        rustc_version=rustc_version,
        source=source,
        baselines=baselines,
    )


def validate_gate(payload: dict) -> None:
    if payload.get("cargo_profile") != "release":
        raise CampaignError("gate requires the release profile")
    status = str(payload.get("status"))
    if status in {"FAIL", "INCOMPLETE"}:
        raise CampaignError(f"gate rejected campaign status {status}")


def baseline_from(campaign: dict, baselines: dict, baselines_path: Path) -> dict:
    """Return baselines with this campaign's medians, or refuse it."""
    cid = campaign.get("campaign_id")
    if baselines.get("campaign_id") is not None:
        raise CampaignError(
            f"baseline already recorded from {baselines['campaign_id']}; "
            "changing it needs the new number, its campaigns and a rationale in one commit"
        )
    if campaign.get("user") != CONTROLLED_USER or campaign.get("host") not in allowed_gate_hosts(baselines_path):
        raise CampaignError(
            f"{cid}: measured by {campaign.get('user')}@{campaign.get('host')}; "
            f"a baseline is authoritative only from {CONTROLLED_USER}@rand-m5"
        )
    source = campaign.get("source")
    if not isinstance(source, dict) or source.get("equivalent") is not True:
        raise CampaignError(f"{cid}: not measured on clean baseline source {baselines['sha']}")
    if campaign.get("cargo_profile") != "release" or campaign.get("status") not in {"MEASURED", "PASS"}:
        raise CampaignError(f"{cid}: needs the release profile and every case measured")
    updated = json.loads(json.dumps(baselines))
    for case in campaign["cases"]:
        updated["cases"][case["id"]]["baseline_median_ms_per_run"] = case["median_ms_per_run"]
    updated.update(campaign_id=cid, host=campaign["host"], user=campaign["user"],
                   timed_iters=campaign["cases"][0].get("timed_iters"))
    return updated


def record_baseline(report_dir: Path, campaign_id: str) -> None:
    try:
        assert_controlled_identity()
    except GateHostError as exc:
        raise CampaignError(str(exc)) from exc
    campaign = load_json(report_dir / f"{campaign_id}.campaign.json")
    updated = baseline_from(campaign, load_baselines(), BASELINES_PATH)
    BASELINES_PATH.write_text(json.dumps(updated, indent=2) + "\n", encoding="utf-8")
    write_index(report_dir, updated)
    print(f"recorded baseline from {campaign_id}; commit baselines.json with the campaign")


def publish(report_dir: Path) -> None:
    if git("diff", "--cached", "--name-only").strip():
        raise CampaignError("refusing to publish: the index already has staged files")
    write_index(report_dir)
    check_index(report_dir)
    relative = report_dir.relative_to(ROOT).as_posix()
    git("add", "--", relative)
    names = git("diff", "--cached", "--name-only")
    for line in names.splitlines():
        if line and not line.startswith(f"{relative}/"):
            raise CampaignError(f"publish staged a path outside the report dir: {line}")
    print(names, end="")
    print(f"staged {relative}/ only; commit the evidence yourself")


def show(report_dir: Path) -> None:
    write_index(report_dir)
    campaigns = load_campaigns(report_dir)
    print(f"Index: {report_dir / 'index.html'}")
    if not campaigns:
        raise CampaignError(f"no campaign HTML under {report_dir}/")
    latest = report_dir / campaigns[0]["report_html"]
    print(f"Latest: {latest}")
    opener = shutil.which("open") or shutil.which("xdg-open")
    if opener:
        subprocess.run([opener, str(latest)], check=False)


def expect_refusal(action, needle: str) -> None:
    try:
        action()
    except CampaignError as exc:
        if needle not in str(exc):
            raise
    else:
        raise CampaignError(f"self-check: expected a refusal naming {needle!r}")


def self_check() -> None:
    """Package fixed harness JSON in a temp directory; touches no report and runs no benchmark."""
    import tempfile

    baselines = load_baselines()
    blank = json.loads(json.dumps(baselines))
    blank.update(campaign_id=None, host=None, user=None)
    for spec in blank["cases"].values():
        spec.update(baseline_median_ms_per_run=None, max_ms_per_run=None)
    harness = {
        "schema": HARNESS_SCHEMA,
        "cargo_profile": "release",
        "runtime": "self-check",
        "inputs": {"clock": "ManualClock"},
        "cases": [
            {"id": case_id, "label": case_id, "timed_iters": 101, "warmup_iters": 5,
             "median_ms_per_run": 2.0, "ms_per_run": 2.5, "min_ms_per_run": 1.0,
             "max_ms_per_run_observed": 4.0, "total_ms": 252.5,
             "store_calls_per_run": {"list_active": 1}}
            for case_id in CASE_IDS
        ],
    }
    good = {"baseline_sha": "a" * 40, "equivalent": True, "dirty": False, "paths_outside_harness": []}
    when = datetime(2026, 12, 3, 18, 0, tzinfo=timezone.utc)
    with tempfile.TemporaryDirectory() as tmp:
        report_dir = Path(tmp)

        def package(minute: int, **overrides) -> dict:
            args = dict(report_dir=report_dir, harness=harness, host="rand-m5", user=CONTROLLED_USER,
                        git_revision="a" * 40, rustc_version="rustc 1.98.1 (self-check)",
                        source=good, baselines=blank, when=when.replace(minute=minute))
            args.update(overrides)
            return package_campaign(**args)

        first = package(0)
        if first["status"] != "MEASURED" or first["campaign_id"] != "20261203T180000Z-rand-m5":
            raise CampaignError(f"self-check: unexpected campaign {first['campaign_id']} {first['status']}")
        check_index(report_dir, blank)
        expect_refusal(lambda: package(0), "refusing to overwrite")
        recorded = baseline_from(first, blank, BASELINES_PATH)
        if recorded["cases"]["dispatch_due_1"]["baseline_median_ms_per_run"] != 2.0:
            raise CampaignError("self-check: baseline is not the campaign median")
        expect_refusal(lambda: baseline_from(first, recorded, BASELINES_PATH), "already recorded")
        other_user = package(1, user="developer")
        expect_refusal(lambda: baseline_from(other_user, blank, BASELINES_PATH), "authoritative only")
        other_host = package(2, host="laptop")
        expect_refusal(lambda: baseline_from(other_host, blank, BASELINES_PATH), "authoritative only")
        moved = package(3, source={**good, "equivalent": False})
        expect_refusal(lambda: baseline_from(moved, blank, BASELINES_PATH), "baseline source")
        slow = json.loads(json.dumps(blank))
        slow["cases"]["dispatch_due_100"]["max_ms_per_run"] = 1.0
        failed = package(4, baselines=slow)
        if failed["status"] != "FAIL":
            raise CampaignError(f"self-check: expected FAIL against a 1 ms ceiling, got {failed['status']}")
        expect_refusal(lambda: validate_gate(failed), "FAIL")
        short = {**harness, "cases": harness["cases"][:2]}
        if package(5, harness=short)["status"] != "INCOMPLETE":
            raise CampaignError("self-check: a missing case must be INCOMPLETE")
    print("self-check ok")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report-dir", type=Path, default=REPORT_DIR,
                        help="write and read campaigns here (default: site/reports/benchmark-cron)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--index-only", action="store_true", help="regenerate index.html and exit")
    mode.add_argument("--check", action="store_true", help="fail when index.html is stale")
    mode.add_argument("--show", action="store_true", help="rebuild the index and open the newest report")
    mode.add_argument("--publish", action="store_true", help="stage the report directory only")
    mode.add_argument("--self-check", action="store_true", help="run the packager against a temp directory")
    mode.add_argument("--gate", action="store_true",
                      help="run a fresh campaign on an allowed host; fail on FAIL or INCOMPLETE")
    mode.add_argument("--record-baseline", metavar="CAMPAIGN_ID",
                      help="write baselines.json from a controlled-host campaign at the baseline revision")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    report_dir = args.report_dir.resolve()
    try:
        if args.self_check:
            self_check()
        elif args.index_only:
            write_index(report_dir)
            print(f"wrote {report_dir / 'index.html'}")
        elif args.check:
            check_index(report_dir)
            print("index.html matches *.campaign.json")
        elif args.show:
            show(report_dir)
        elif args.publish:
            publish(report_dir)
        elif args.record_baseline:
            record_baseline(report_dir, args.record_baseline)
        else:
            if args.gate:
                try:
                    assert_gate_host(BASELINES_PATH)
                except GateHostError as exc:
                    raise CampaignError(str(exc)) from exc
            payload = run_campaign(report_dir)
            if args.gate:
                validate_gate(payload)
            print(f"wrote {payload['campaign_id']} status={payload['status']} "
                  f"host={payload['user']}@{payload['host']}")
    except CampaignError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
