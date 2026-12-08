"""Precompute every displayed value and chart option into the render JSON."""

import copy
import html
import json
import math
from pathlib import Path
import re

ROOT_PATH = "site/reports/benchmark"
UNAVAILABLE = "unavailable"
UI = dict(
    home_href="index.html",
    title="Benchmark results",
    intro="Runtime throughput and latency across measured releases.",
    recent="Recent results",
    history="Final run per release",
    runs="All runs, newest first",
    provenance="Provenance",
    method="Method",
    details="Run reports",
    data="JSON",
    home="Benchmarks",
    statistics="Every measured metric",
    footer="Final run = newest recorded time within a recorded release; ties are errors. Untagged releases are unavailable. Raw audit files are retained.",
    historical="Historical average = mean of earlier campaign values, excluding this run. Historical Monty measurements are original campaign means.",
    benchmark="Benchmark",
    release="Release",
    metric="Metric",
    value="Value",
    result="Result",
    report="Run report",
    table_headers=[
        "Metric / unit",
        "Median",
        "Mean / observed",
        "p99",
        "Sigma",
        "Min",
        "Max",
        "Count",
        "Floor",
        "Prior average",
        "Change",
        "Result",
    ],
    provenance_labels=dict(
        branch="Branch",
        measured_commit="Commit",
        benchmark_tag="Tag",
        toolchain="Toolchain",
        utc="Time (UTC)",
        host="Machine",
        account="Account",
        profile="Profile",
        harness="Harness",
    ),
    machine_labels=dict(
        model="Model", cpu="CPU", cores="Cores", memory="Memory", os="OS"
    ),
    median="Median",
    band="Mean ±1σ; whiskers min…p99",
    floor="Floor",
    distribution="Distribution across run medians",
)


def fmt(value, integer=False):
    if value is None:
        return UNAVAILABLE
    if isinstance(value, (float, int)):
        return f"{value:,.0f}" if integer else f"{value:,.2f}"
    return str(value)


def metric_value(metric):
    record = next(iter(metric["sides"].values()))
    s = record["aggregates"]
    return s["median"] if s["median"] is not None else s["mean"]


def rows_for(report):
    rows = []
    for metric in report["metrics"]:
        for side, record in metric["sides"].items():
            s = record["aggregates"]
            integer = (
                report["provenance"]["benchmark"] == "sqlite"
                or metric["unit"] == "bytes"
            )
            change = record["change_percent"]
            rows.append(
                dict(
                    cells=[
                        metric["id"] + " / " + side + " · " + metric["unit"],
                        *[
                            fmt(s[k], integer or k == "count")
                            for k in (
                                "median",
                                "mean",
                                "p99",
                                "sigma",
                                "min",
                                "max",
                                "count",
                            )
                        ],
                        fmt(metric["floor"], integer),
                        fmt(record["historical_average"], integer),
                        UNAVAILABLE if change is None else f"{change:+.2f}%",
                        metric["verdict"],
                    ],
                    verdict=metric["verdict"],
                )
            )
    return rows


def provenance_rows(report):
    p = report["provenance"]
    rows = [
        dict(label=label, value=fmt(p.get(key) or UNAVAILABLE))
        for key, label in UI["provenance_labels"].items()
    ]
    rows.extend(
        dict(label=label, value=fmt(p["machine"][key]))
        for key, label in UI["machine_labels"].items()
    )
    return rows


def chart_for(benchmark, metric_id, items):
    points = []
    for report in items:
        metric = next((m for m in report["metrics"] if m["id"] == metric_id), None)
        if metric:
            points.append((report, metric))
    if not points:
        return None
    first = points[0][1]
    sqlite = benchmark == "sqlite"
    floor = first["floor"]
    labels = [
        r["release"].removeprefix("benchmark-") + " · " + r["provenance"]["utc"][:10]
        for r, m in points
    ]
    values = []
    medians = []
    for report, metric in points:
        record = next(iter(metric["sides"].values()))
        s = record["aggregates"]
        integer = sqlite
        tooltip = "<br>".join(
            html.escape(v)
            for v in [
                report["provenance"]["campaign_id"],
                metric_id + " · " + metric["unit"],
                "Median: " + fmt(s["median"], integer),
                "Mean: " + fmt(s["mean"], integer),
                "p99: " + fmt(s["p99"], integer),
                "Sigma: " + fmt(s["sigma"], integer),
                "Min: " + fmt(s["min"], integer),
                "Floor: " + fmt(floor, integer),
                metric["verdict"],
                *[
                    f"Run {r['repetition'] + 1}: {fmt(r['value'], integer)}; errors {r['errors']}"
                    for r in record["runs"]
                ],
            ]
        )
        color = "#be394b" if metric["verdict"] == "FAIL" else "#087c65"
        value = (
            [s["mean"] - s["sigma"], s["mean"] + s["sigma"], s["min"], s["p99"]]
            if sqlite
            else metric_value(metric)
        )
        values.append(
            dict(
                value=value,
                tooltip=tooltip,
                itemStyle=dict(
                    color=color, color0=color, borderColor=color, borderColor0=color
                ),
            )
        )
        medians.append(dict(value=s["median"], tooltip=tooltip))
    series = [
        dict(
            name=UI["band"] if sqlite else metric_id,
            type="candlestick" if sqlite else "line",
            data=values,
            itemStyle=dict(
                color="#087c65",
                color0="#087c65",
                borderColor="#087c65",
                borderColor0="#087c65",
                borderWidth=0,
            ),
            barMaxWidth=30,
            symbolSize=7,
            connectNulls=False,
        )
    ]
    y_axis = dict(
        type="value",
        name=first["unit"],
        axisLabel=dict(hideOverlap=True, showMinLabel=False),
        nameTextStyle=dict(align="left", fontSize=11),
        splitLine=dict(lineStyle=dict(color="#edf0f4")),
    )
    if sqlite:
        series.append(
            dict(
                name=UI["median"],
                type="scatter",
                data=medians,
                symbolSize=7,
                itemStyle=dict(color="#182d44"),
            )
        )
        series[0]["markLine"] = dict(
            symbol="none",
            silent=True,
            label=dict(
                formatter=UI["floor"] + " " + fmt(floor, True), position="insideEndTop"
            ),
            lineStyle=dict(type="dashed", color="#a8b3c0"),
            data=[dict(yAxis=floor)],
        )
        lows = [m["sides"]["sc-runtime"]["aggregates"]["min"] for r, m in points] + [
            floor
        ]
        highs = [m["sides"]["sc-runtime"]["aggregates"]["p99"] for r, m in points]
        pad = max((max(highs) - min(lows)) * 0.15, 1000)
        # Coordinate scaling and rounded ticks are presentation values in JSON.
        # Preserve source statistics and raw-rate tooltips at full precision.
        scale = 1000
        low = max(0, min(lows) - pad) / scale
        high = (max(highs) + pad) / scale
        target = (high - low) / 4
        magnitude = 10 ** math.floor(math.log10(target))
        step = next(
            n * magnitude for n in (1, 2, 2.5, 5, 10) if n * magnitude >= target
        )
        y_axis.update(
            min=math.floor(low / step) * step,
            max=math.ceil(high / step) * step,
            interval=step,
        )
        y_axis["axisLabel"]["formatter"] = "{value}k"
        for point in values:
            point["value"] = [v / scale for v in point["value"]]
        for point in medians:
            point["value"] /= scale
        series[0]["markLine"]["data"][0]["yAxis"] = floor / scale
    return dict(
        title=benchmark + " / " + metric_id,
        caption=UI["band"] if sqlite else first["rule"],
        coordinate_scale=1000 if sqlite else 1,
        option=dict(
            animation=False,
            grid=dict(left=68, right=20, top=38, bottom=58),
            tooltip=dict(trigger="axis", confine=True),
            xAxis=dict(
                type="category",
                data=labels,
                axisLabel=dict(hideOverlap=True, interval="auto", fontSize=10),
            ),
            yAxis=y_axis,
            series=series,
        ),
    )


def slug(value):
    return re.sub(r"[^A-Za-z0-9.-]+", "-", value)


def build_pages(root, reports, config):
    base = root / ROOT_PATH
    pages = base / "pages"
    pages.mkdir(parents=True, exist_ok=True)
    groups = {}
    for report in reports:
        groups.setdefault(
            (report["provenance"]["benchmark"], report["release"]), []
        ).append(report)
    final = []
    run_links = []
    for (benchmark, release), runs in sorted(groups.items()):
        runs = sorted(runs, key=lambda r: r["provenance"]["utc"], reverse=True)
        if len({r["provenance"]["utc"] for r in runs}) != len(runs):
            raise ValueError("ambiguous final run")
        filename = benchmark + "-" + slug(release)
        final.append(runs[0])
        run_links.append(
            dict(label=benchmark + " · " + release, href=filename + ".html")
        )
        sections = [
            dict(
                title=r["provenance"]["campaign_id"],
                time=r["provenance"]["utc"],
                verdict=r["verdict"],
                note=r["recorded_flag_note"],
                verdict_origin=r["verdict_origin"],
                rows=rows_for(r),
                provenance=provenance_rows(r),
            )
            for r in runs
        ]
        charts = [
            chart_for(benchmark, m["id"], list(reversed(runs)))
            for m in runs[0]["metrics"]
        ]
        page = dict(
            schema="sc-bench-page/1",
            kind="runs",
            ui=copy.deepcopy(UI),
            title=benchmark + " · " + release,
            intro=runs[0]["description"],
            recent=[],
            links=[],
            charts=charts,
            sections=sections,
            source_data=[
                f"../data/{benchmark}/{r['provenance']['campaign_id']}-report-2.json"
                for r in runs
            ],
        )
        (pages / (filename + ".json")).write_text(
            json.dumps(page, indent=2, allow_nan=False) + "\n"
        )
    final.sort(key=lambda r: r["provenance"]["utc"])
    latest = {}
    for r in final:
        latest[r["provenance"]["benchmark"]] = r
    recent = []
    for benchmark in ("sqlite", "hook", "monty"):
        if benchmark not in latest:
            continue
        r = latest[benchmark]
        m = next(
            (m for m in r["metrics"] if m["id"] in ("write", "monty-warm", "monty")),
            r["metrics"][0],
        )
        recent.append(
            dict(
                cells=[
                    benchmark,
                    r["release"],
                    m["id"],
                    fmt(metric_value(m), benchmark == "sqlite") + " " + m["unit"],
                    r["verdict"],
                ],
                href=benchmark + "-" + slug(r["release"]) + ".html",
                verdict=r["verdict"],
            )
        )
    charts = []
    for benchmark in ("sqlite", "hook", "monty"):
        items = [r for r in final if r["provenance"]["benchmark"] == benchmark]
        if not items:
            continue
        ids = config[benchmark]["main_metrics"]
        charts.extend(c for metric in ids if (c := chart_for(benchmark, metric, items)))
    page = dict(
        schema="sc-bench-page/1",
        kind="main",
        ui=copy.deepcopy(UI),
        title=UI["title"],
        intro=UI["intro"],
        recent=recent,
        links=run_links,
        charts=charts,
        sections=[],
        source_data=[
            f"../data/{r['provenance']['benchmark']}/{r['provenance']['campaign_id']}-report-2.json"
            for r in reports
        ],
    )
    (pages / "index.json").write_text(
        json.dumps(page, indent=2, allow_nan=False) + "\n"
    )
