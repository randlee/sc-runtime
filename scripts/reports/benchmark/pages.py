"""Precompute every displayed value and chart option into the render JSON."""

import copy
import html
import json
import math
from pathlib import Path
import re

ROOT_PATH = "site/reports/benchmark"
UNAVAILABLE = "unavailable"
# ECharts empty data value; a null data item makes ECharts throw.
EMPTY = "-"
UI = dict(
    home_href="index.html",
    title="Benchmark results",
    intro="Runtime throughput and latency across measured releases.",
    recent="Recent results",
    history="Performance history",
    runs="All runs, newest first",
    provenance="Provenance",
    method="Method",
    details="Run reports",
    data="JSON",
    home="Benchmarks",
    statistics="Every measured metric",
    footer="Tagged releases use their newest recorded run; ties are errors. Untagged campaigns are plotted individually, with release unavailable. Raw audit files are retained.",
    historical="Historical average = mean of earlier campaign values, excluding this run.",
    tested="What is tested",
    tested_labels=dict(
        operation="Operation",
        inputs="Inputs",
        samples="Samples and repetitions",
        metric="Metric and unit",
        statistic="Statistic",
        host="Host",
    ),
    pass_label="Pass condition",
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
        "P99 (NEAREST RANK)",
        "Sigma",
        "Min",
        "Max",
        "Count",
        "Floor / ceiling",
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
    band="Box chart p10–p90 · wick chart p1–p99 (linear) · median dot",
    floor="floor",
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
    rows = []
    for key, label in UI["provenance_labels"].items():
        value = fmt(p.get(key) or UNAVAILABLE)
        if key == "toolchain":
            value = value.splitlines()[0]
        rows.append(dict(label=label, value=value))
    rows.extend(
        dict(
            label=label,
            value=fmt(
                p.get("attestation", {}).get("machine", p.get("machine", {})).get(key)
            )
            + (" · attested at conversion (rand-m5)" if "attestation" in p else ""),
        )
        for key, label in UI["machine_labels"].items()
    )
    for python in p.get("python_versions", []):
        rows.append(
            dict(
                label="Python", value=python["version"] + " · " + python["interpreter"]
            )
        )
    if "python" in p:
        marker = (
            ""
            if p["python"]["classification"] == "recorded at run"
            else " · attested at conversion (rand-m5)"
        )
        rows.append(dict(label="Python", value=p["python"]["value"] + marker))
    return rows


def axis_bounds(lows, highs, extra_lower_step=False):
    pad = max((max(highs) - min(lows)) * 0.15, 1)
    low = max(0, min(lows) - pad)
    high = max(highs) + pad
    target = (high - low) / 4
    magnitude = 10 ** math.floor(math.log10(target))
    step = next(n * magnitude for n in (1, 2, 2.5, 5, 10) if n * magnitude >= target)
    return dict(
        min=max(0, math.floor(low / step) * step - (step if extra_lower_step else 0)),
        max=math.ceil(high / step) * step,
        interval=step,
    )


def release_label(report):
    if report["release"] == "unavailable":
        return report["provenance"]["utc"][5:7] + "/" + report["provenance"]["utc"][:4]
    label = report["release"].removeprefix("benchmark-").removeprefix("v")
    return re.sub(r"^(\d+\.\d+)\.0(?=$|-)", r"\1", label)


def chart_for(benchmark, metric_id, items):
    ids = metric_id if isinstance(metric_id, list) else [metric_id]
    available = {m["id"]: m for r in items for m in r["metrics"]}
    ids = [key for key in ids if key in available]
    if not ids:
        return None
    sqlite = benchmark == "sqlite"
    scale = 1000 if sqlite else 1
    all_lows, all_highs = [], []
    dual = sqlite and len(ids) == 2
    positioned_series = []
    series = []
    axes = []
    labels = [release_label(r) for r in items]
    legend = []
    spread = False
    for index, key in enumerate(ids):
        first = available[key]
        values, medians, lows, highs = [], [], [], []
        color = ("#376bb2", "#07856e")[index % 2]
        distributed = any(
            next(iter(m["sides"].values())).get("chart_percentiles") is not None
            for r in items
            for m in r["metrics"]
            if m["id"] == key
        )
        spread = spread or distributed
        for report in items:
            metric = next((m for m in report["metrics"] if m["id"] == key), None)
            if metric is None:
                values.append(EMPTY)
                medians.append(EMPTY)
                continue
            record = next(iter(metric["sides"].values()))
            s = record["aggregates"]
            q = record.get("chart_percentiles") or {}
            text = [
                report["provenance"]["campaign_id"],
                "Release: " + report["release"],
                "Time: " + report["provenance"]["utc"],
                key + " · " + metric["unit"],
                "Median: " + fmt(s["median"], sqlite),
                "Chart p1 (linear): " + fmt(q.get("p01"), sqlite),
                "Chart p10 (linear): " + fmt(q.get("p10"), sqlite),
                "Chart p90 (linear): " + fmt(q.get("p90"), sqlite),
                "Chart p99 (linear): " + fmt(q.get("p99"), sqlite),
                "Aggregate p99 (nearest rank): " + fmt(s["p99"], sqlite),
                "Mean: " + fmt(s["mean"], sqlite),
                ("Floor: " if sqlite else "Ceiling: ") + fmt(metric["floor"], sqlite),
                metric["verdict"],
            ]
            tooltip = "<br>".join(html.escape(t) for t in text)
            tint = "#be394b" if metric["verdict"] == "FAIL" else color
            value = (
                [q["p10"] / scale, q["p90"] / scale, q["p01"] / scale, q["p99"] / scale]
                if distributed
                else metric_value(metric) / scale
            )
            values.append(
                dict(
                    value=value,
                    tooltip=tooltip,
                    itemStyle=dict(
                        color=tint,
                        color0=tint,
                        borderColor=tint,
                        borderColor0=tint,
                        borderWidth=1,
                    ),
                )
            )
            medians.append(
                dict(
                    value=s["median"] / scale if distributed else None, tooltip=tooltip
                )
            )
            lows.append((q["p01"] if distributed else metric_value(metric)) / scale)
            highs.append((q["p99"] if distributed else metric_value(metric)) / scale)
        axis_index = index if dual else 0
        item = dict(
            name=key,
            type="candlestick" if distributed else "line",
            data=values,
            yAxisIndex=axis_index,
            itemStyle=dict(
                color=color,
                color0=color,
                borderColor=color,
                borderColor0=color,
                borderWidth=1,
            ),
            barWidth=16,
            barGap="20%",
            symbolSize=7,
            connectNulls=False,
        )
        if first["floor"] is not None:
            floor = first["floor"] / scale
            lows.append(floor)
            highs.append(floor)
            item["markLine"] = dict(
                symbol="none",
                silent=True,
                label=dict(
                    formatter=UI["floor"] if sqlite else "ceiling",
                    position="insideStartBottom" if dual and index else "insideEndTop",
                    color=color,
                ),
                lineStyle=dict(type="dashed", color=color),
                data=[dict(yAxis=floor)],
            )
        all_lows.extend(lows)
        all_highs.extend(highs)
        series.append(item)
        positioned_series.append((item, index))
        legend.append(dict(name=key, itemStyle=dict(color=color, borderWidth=0)))
        if distributed:
            dot = dict(
                name=key + " · " + UI["median"],
                type="scatter",
                data=medians,
                yAxisIndex=axis_index,
                symbolSize=7,
                symbolOffset=[0, 0],
                itemStyle=dict(color="#182d44"),
            )
            series.append(dot)
            positioned_series.append((dot, index))
        if not axes or dual:
            axis = dict(
                type="value",
                name=key if dual else first["unit"],
                axisLabel=dict(
                    hideOverlap=True,
                    showMinLabel=False,
                    color=color if dual else "#627289",
                ),
                axisLine=dict(show=dual, lineStyle=dict(color=color)),
                nameTextStyle=dict(
                    align="right" if dual and index else "left",
                    fontSize=11,
                    color=color if dual else "#627289",
                ),
                splitLine=dict(lineStyle=dict(color="#edf0f4")),
            )
            if dual:
                axis.update(axis_bounds(lows, highs, extra_lower_step=index == 1))
                axis["axisLabel"]["formatter"] = "{value}k"
            axes.append(axis)
    if sqlite and not dual:
        axes[0].update(axis_bounds(all_lows, all_highs))
        axes[0]["axisLabel"]["formatter"] = "{value}k"
    if len(ids) == 2:
        # Three precomputed sub-slots put the release label between both boxes.
        labels = [text for release in labels for text in ("", release, "")]
        for item, index in positioned_series:
            item["data"] = [
                slot
                for point in item["data"]
                for slot in (
                    (point, EMPTY, EMPTY) if index == 0 else (EMPTY, EMPTY, point)
                )
            ]
    return dict(
        title=benchmark + " / " + " + ".join(ids),
        caption=(UI["band"] + " · " + available[ids[0]]["unit"])
        if spread
        else available[ids[0]]["rule"],
        coordinate_scale=scale,
        option=dict(
            animation=False,
            legend=dict(data=legend, top=0, textStyle=dict(fontSize=10)),
            grid=dict(left=68, right=68 if dual else 20, top=60, bottom=72),
            tooltip=dict(trigger="axis", confine=True),
            xAxis=dict(
                type="category",
                data=labels,
                axisLabel=dict(
                    hideOverlap=True,
                    interval=0 if len(ids) == 2 else "auto",
                    rotate=45,
                    fontSize=10,
                ),
            ),
            yAxis=axes if dual else axes[0],
            series=series,
        ),
    )


BENCHMARKS = ("sqlite", "hook")


def tested_block(config, benchmark):
    t = config[benchmark]["tested"]
    rows = [
        dict(label=label, value=t[key]) for key, label in UI["tested_labels"].items()
    ]
    rows.insert(5, dict(label=UI["pass_label"], value=t["pass"]))
    return dict(title=UI["tested"] + ": " + benchmark, rows=rows)


def chart_tested(config, benchmark, chart):
    t = config[benchmark]["tested"]
    cases = config[benchmark]["cases"]
    names = [s["name"] for s in chart["option"]["series"] if s["type"] != "scatter"]
    lines = [cases[n.rsplit("-", 1)[0] if benchmark == "hook" else n] for n in names]
    if benchmark == "hook":
        lines.append(
            " ".join(
                ("Cold" if n.endswith("-cold") else "Warm") + " (" + n + ")."
                for n in names
            )
            + " "
            + t["samples"]
        )
    else:
        lines.append(t["samples"])
    return lines + [t["metric"], t["statistic"], UI["pass_label"] + ": " + t["pass"]]


def slug(value):
    return re.sub(r"[^A-Za-z0-9.-]+", "-", value)


def build_pages(root, reports, config, write_index=True):
    reports = copy.deepcopy(reports)
    for report in reports:
        if report["provenance"]["benchmark"] != "hook":
            continue
        for metric in report["metrics"]:
            kind, state = metric["id"].rsplit("-", 1)
            ceiling_kind = "python" if kind.startswith("python") else kind
            ceiling = config["hook"]["ceilings_ms"][ceiling_kind][state]
            metric["floor"] = ceiling
            metric["rule"] = "median <= ceiling"
            metric["verdict"] = "PASS" if metric_value(metric) <= ceiling else "FAIL"
        report["verdict"] = (
            "PASS" if all(m["verdict"] == "PASS" for m in report["metrics"]) else "FAIL"
        )
        report["verdict_origin"] = "Derived from hook median ceilings"
    base = root / ROOT_PATH
    pages = base / "pages"
    pages.mkdir(parents=True, exist_ok=True)
    rendered_pages = {}
    alias_pages = {}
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
        if release == UNAVAILABLE:
            continue
        filename = benchmark + "-" + runs[0]["provenance"]["campaign_id"]
        final.append(runs[0])
        run_links.append(
            dict(label=benchmark + " · " + release, href=filename + ".html")
        )
        sections = [
            dict(
                title=r["provenance"]["campaign_id"],
                time=r["provenance"]["utc"],
                verdict=r["verdict"],
                note=r.get("error") or r["recorded_flag_note"],
                verdict_origin=r["verdict_origin"],
                rows=rows_for(r),
                provenance=provenance_rows(r),
            )
            for r in runs
        ]
        chronological = list(reversed(runs))
        if benchmark == "sqlite":
            charts = [chart_for(benchmark, ["write", "transaction"], chronological)]
        elif benchmark == "hook":
            runtimes = list(
                dict.fromkeys(m["id"].rsplit("-", 1)[0] for m in runs[0]["metrics"])
            )
            charts = [
                chart_for(
                    benchmark, [runtime + "-cold", runtime + "-warm"], chronological
                )
                for runtime in runtimes
            ]
        else:
            raise ValueError("unknown benchmark " + benchmark)
        charts = [chart for chart in charts if chart]
        for chart in charts:
            chart["tested"] = chart_tested(config, benchmark, chart)
        page = dict(
            schema="sc-bench-page/1",
            kind="runs",
            ui=copy.deepcopy(UI),
            title=benchmark + " · " + release,
            intro=config[benchmark].get("run_description", runs[0]["description"]),
            tested=[tested_block(config, benchmark)],
            recent=[],
            links=[],
            charts=charts,
            sections=sections,
            percentile_method=runs[0]["percentile_method"],
            provenance_note="Attested fields: attested at conversion (rand-m5). Details are retained in the JSON.",
            source_data=[
                f"../data/{benchmark}/{r['provenance']['campaign_id']}-report-{r['revision']}.json"
                for r in runs
            ],
        )
        for run in runs:
            rendered_pages[benchmark + "-" + run["provenance"]["campaign_id"]] = page
        alias = benchmark + "-" + slug(release)
        rendered_pages[alias] = page
        alias_pages[alias] = page
    final.sort(key=lambda r: r["provenance"]["utc"])
    latest = {}
    for r in final:
        latest[r["provenance"]["benchmark"]] = r
    recent = []
    for benchmark in BENCHMARKS:
        if benchmark not in latest:
            continue
        r = latest[benchmark]
        if not r["metrics"]:
            continue
        m = next(
            (m for m in r["metrics"] if m["id"] in ("write", "monty-warm")),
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
                href=benchmark + "-" + r["provenance"]["campaign_id"] + ".html",
                verdict=r["verdict"],
            )
        )
    charts = []
    for benchmark in BENCHMARKS:
        items = sorted(
            [
                r
                for r in reports
                if r["provenance"]["benchmark"] == benchmark
                and r["release"] == "unavailable"
            ]
            + [
                r
                for r in final
                if r["provenance"]["benchmark"] == benchmark
                and r["release"] != "unavailable"
            ],
            key=lambda r: r["provenance"]["utc"],
        )
        if not items:
            continue
        if benchmark == "hook":
            runtimes = list(
                dict.fromkeys(m["id"].rsplit("-", 1)[0] for m in items[-1]["metrics"])
            )
            # Main page: warm only; run reports keep cold and warm.
            added = [
                chart_for(benchmark, runtime + "-warm", items) for runtime in runtimes
            ]
        else:
            ids = config[benchmark]["main_metrics"]
            added = [c for metric in ids if (c := chart_for(benchmark, metric, items))]
        for chart in added:
            chart["tested"] = chart_tested(config, benchmark, chart)
        charts.extend(added)
    page = dict(
        schema="sc-bench-page/1",
        kind="main",
        ui=copy.deepcopy(UI),
        title=UI["title"],
        intro=UI["intro"],
        tested=[tested_block(config, b) for b in BENCHMARKS],
        recent=recent,
        links=run_links,
        charts=charts,
        sections=[],
        percentile_method=reports[0]["percentile_method"],
        provenance_note="",
        source_data=[
            f"../data/{r['provenance']['benchmark']}/{r['provenance']['campaign_id']}-report-{r['revision']}.json"
            for r in reports
        ],
    )
    if write_index:
        for name, rendered in alias_pages.items():
            (pages / (name + ".json")).write_text(
                json.dumps(rendered, indent=2, allow_nan=False) + "\n"
            )
        (pages / "index.json").write_text(
            json.dumps(page, indent=2, allow_nan=False) + "\n"
        )
    return rendered_pages
