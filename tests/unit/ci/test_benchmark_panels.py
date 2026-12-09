"""Deterministic checks against the approved historical benchmark panels."""

import json
import importlib.util
import html
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from panel_data import make_vars  # noqa: E402


def normalize_provenance(text, kind):
    text = text.replace(
        "Derived from current floors at conversion",
        "Current throughput floors, zero errors and equal row accounting",
    )
    text = text.replace(" Raw audit files are retained.", "")
    text = re.sub(r"<dt>Attestation</dt><dd>.*?</dd>", "", text, flags=re.S)
    text = re.sub(r"<dt>Hook Python[^<]*</dt>", "<dt>Hook Python</dt>", text)
    text = re.sub(
        r"(<dt>Toolchain · recorded at run</dt><dd>)([^<\n]*)(?:\n[^<]*)?(</dd>)",
        r"\1\2\3",
        text,
    )
    text = text.replace(" · attested at conversion (rand-m5)", "")
    text = text.replace(
        "<dt>Machine</dt><dd>rand-m5.local</dd>", "<dt>Machine</dt><dd>rand-m5</dd>"
    )
    text = text.replace("<th>Mean / observed</th>", "<th>MEAN</th>")
    if kind != "hook":
        return text
    ceilings = {
        "monty-cold": 0.5,
        "monty-warm": 0.25,
        "python-cold": 60,
        "python-warm": 60,
        "process-cold": 8,
        "process-warm": 8,
    }
    text = text.replace(
        '<strong class="measured">MEASURED</strong>',
        '<strong class="pass">PASS</strong>',
    )
    text = text.replace(
        "Descriptive measurement; no threshold",
        "Median latency at or below configured ceilings",
    )
    text = text.replace("<th>Floor</th>", "<th>Threshold</th>")

    def row(match):
        cells = re.findall(r"<td>.*?</td>", match.group(), flags=re.S)
        if len(cells) != 12:
            return match.group()
        name = re.sub(r"<.*?>", "", cells[0]).split(" / ", 1)[0]
        if name not in ceilings:
            return match.group()
        cells[8] = f"<td>{ceilings[name]:.2f}</td>"
        cells[11] = "<td>PASS</td>"
        return "<tr>" + "".join(cells) + "</tr>"

    return re.sub(r"<tr>.*?</tr>", row, text, flags=re.S)


class BenchmarkPanelsTests(unittest.TestCase):
    def test_historical_hook_thresholds_are_derived_without_changing_input(self):
        path = ROOT / "site/reports/benchmark/data/hook-20261207T163836Z-rand-m5.json"
        original = path.read_bytes()
        run = json.loads(original)
        spec = importlib.util.spec_from_file_location(
            "benchmark_threshold_render", ROOT / "scripts/benchmark/render.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        module.apply_hook_thresholds([run])
        self.assertEqual(run["run"]["verdict"], "PASS")
        self.assertTrue(all(row["cells"][-1] == "PASS" for row in run["run"]["rows"]))
        self.assertEqual(run["run"]["rows"][0]["cells"][8], "0.50")
        self.assertEqual(path.read_bytes(), original)
        point = run["charts"][0]["data"]["points"][0]
        point["median"] = 0.500001
        module.apply_hook_thresholds([run])
        self.assertEqual(run["run"]["verdict"], "FAIL")
        self.assertEqual(run["run"]["rows"][0]["cells"][-1], "FAIL")

    def test_prior_average_uses_earlier_run_values(self):
        spec = importlib.util.spec_from_file_location(
            "benchmark_render", ROOT / "scripts/benchmark/render.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        runs = [
            make_vars(
                "sqlite",
                {},
                str(index),
                f"2026-12-0{index}T00:00:00Z",
                "PASS",
                [("write", "row writes/s", [value], None)],
            )
            for index, value in ((1, 100), (2, 200), (3, 300))
        ]
        module.apply_history(list(reversed(runs)))
        self.assertEqual(
            runs[0]["run"]["rows"][0]["cells"][9:11], ["unavailable", "unavailable"]
        )
        self.assertEqual(runs[2]["run"]["rows"][0]["cells"][9:11], ["150", "+100.00%"])

    def test_machine_attestation_is_sourced_or_unavailable(self):
        recorded = make_vars(
            "hook", {"host": "rand-m5"}, "x", "2026-12-09T00:00:00Z", "FAIL", []
        )
        provenance = recorded["run"]["provenance"]
        self.assertIn("2026-12-08", recorded["run"]["notes"][0])
        self.assertEqual(provenance["cpu"], "Apple M5 Max")
        missing = make_vars(
            "hook", {"host": "other"}, "x", "2026-12-09T00:00:00Z", "FAIL", []
        )
        self.assertEqual(missing["run"]["provenance"]["cpu"], "unavailable")
        self.assertEqual(missing["run"]["notes"], [])

    def test_reports_are_reproducible_from_committed_vars(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            benchmark = root / "scripts/benchmark"
            site = root / "site/reports/benchmark"
            benchmark.mkdir(parents=True)
            site.mkdir(parents=True)
            shutil.copy2(ROOT / "scripts/benchmark/render.py", benchmark / "render.py")
            shutil.copy2(
                ROOT / "scripts/benchmark/thresholds.py", benchmark / "thresholds.py"
            )
            (root / "release").mkdir()
            shutil.copy2(
                ROOT / "release/benchmark-thresholds.toml",
                root / "release/benchmark-thresholds.toml",
            )
            shutil.copytree(
                ROOT / "scripts/benchmark/report_pack", benchmark / "report_pack"
            )
            shutil.copytree(ROOT / "site/reports/benchmark/data", site / "data")
            subprocess.run(
                [sys.executable, str(benchmark / "render.py")],
                cwd=root,
                check=True,
                timeout=60,
            )
            committed = ROOT / "site/reports/benchmark"
            for path in site.iterdir():
                if path.suffix in (".html", ".xhtml"):
                    with self.subTest(path=path.name):
                        self.assertEqual(
                            path.read_bytes(), (committed / path.name).read_bytes()
                        )
            for identity, timestamp, status in (
                ("failed-run", "2026-12-09T00:00:00Z", "FAIL"),
                ("retry-run", "2026-12-09T00:00:01Z", "PASS"),
            ):
                panel = make_vars(
                    "hook",
                    {"benchmark_tag": "benchmark-v0.5.0"},
                    identity,
                    timestamp,
                    status,
                    [
                        (f"{kind}-{state}", "ms", [100_000], None)
                        for kind in ("monty", "python", "process")
                        for state in ("cold", "warm")
                    ]
                    if status == "PASS"
                    else [],
                    "probe failed" if status == "FAIL" else "",
                )
                panel["what_is_tested"] = "Hook invocation."
                (site / f"data/hook-{identity}.json").write_text(json.dumps(panel))
            subprocess.run(
                [sys.executable, str(benchmark / "render.py")],
                cwd=root,
                check=True,
                timeout=60,
            )
            page = (site / "hook-benchmark-v0.5.0.html").read_text()
            self.assertLess(page.index("retry-run"), page.index("failed-run"))
            self.assertIn("probe failed", page)
            summary = (site / "index.html").read_text()
            self.assertIn("<td>monty-warm</td><td>0.10 ms</td><td>PASS</td>", summary)

    def test_failed_run_is_retained_without_inventing_measurements(self):
        panel = make_vars(
            "hook", {}, "failed", "2026-12-09T00:00:00Z", "FAIL", [], "probe failed"
        )
        self.assertEqual(panel["run"]["verdict"], "FAIL")
        self.assertEqual(panel["run"]["note"], "probe failed")
        self.assertEqual(panel["charts"], [])
        self.assertEqual(panel["run"]["rows"], [])

    def test_historical_chart_options(self):
        script = r"""
const fs = require('fs'), assert = require('assert');
const {option} = require('./scripts/benchmark/report_pack/assets/charts.js');
const expected = JSON.parse(fs.readFileSync('tests/fixtures/benchmark-panels/dc21e54-options.json'));
const ceilings = {'monty-cold': 0.5, 'monty-warm': 0.25, 'python-cold': 60, 'python-warm': 60, 'process-cold': 8, 'process-warm': 8};
function expectedCeilings(reference) {
  for (const series of reference.series) {
    const name = series.name.replace(' · Median', ''), ceiling = ceilings[name];
    if (series.type === 'candlestick') {
      series.markLine = {symbol: 'none', silent: true, label: {formatter: 'ceiling', position: 'insideEndTop'},
        lineStyle: {type: 'dashed', color: series.itemStyle.color}, data: [{yAxis: ceiling}]};
    }
    for (const point of series.data) if (point && point.tooltip)
      point.tooltip = point.tooltip.replaceAll('Floor: unavailable', `Ceiling: ${ceiling.toFixed(2)}`).replaceAll('MEASURED', 'PASS');
  }
}
for (const [kind, id, ref] of [['hook', '20261207T163836Z', 'hook'], ['sqlite', '20261207T163841Z', 'sqlite'],
                               ['sqlite', '20261206T001158Z', 'sqlite-untagged'],
                               ['hook', '20261208T073656Z', 'hook-rc'], ['sqlite', '20261208T073701Z', 'sqlite-rc']]) {
  const panel = JSON.parse(fs.readFileSync(`site/reports/benchmark/data/${kind}-${id}-rand-m5.json`));
  const page = kind === 'hook' ? fs.readFileSync(`site/reports/benchmark/hook-benchmark-${ref === 'hook-rc' ? 'v0.5.0-rc.2' : 'v0.5.0'}.html`, 'utf8') : '';
  const displayed = [...page.matchAll(/<script id="[^"]+" type="application\/json">(.*?)<\/script>/g)].map(m => JSON.parse(m[1]));
  for (const [chartIndex, chart] of panel.charts.entries()) {
    const actual = option(kind === 'hook' ? displayed[chartIndex] : chart.data), reference = expected[ref][chart.title];
    assert(reference, `missing reference ${chart.title}`);
    if (kind === 'hook') {
      assert(actual.series[0].data[4] && actual.series[0].data[5] === '-');
      assert(actual.series[2].data[4] === '-' && actual.series[2].data[5]);
      reference.xAxis.data = reference.xAxis.data.flatMap(label => ['', '', '', '', label, '', '', '', '', '', '']);
      reference.xAxis.axisLabel.interval = 0;
      reference.series.forEach((series, index) => {
        series.data = series.data.flatMap(value => Array.from({length: 11}, (_, slot) => slot === (index < 2 ? 4 : 5) ? value : '-'));
        if (series.type === 'scatter') series.symbolOffset = [0, 0];
      });
      expectedCeilings(reference);
    }
    for (const series of reference.series) for (const point of series.data)
      if (point && point.tooltip) point.tooltip = point.tooltip.replaceAll(' (linear)', '').replaceAll(' (nearest rank)', '');
    assert.deepStrictEqual(actual, reference);
  }
}
const summary = JSON.parse(fs.readFileSync('tests/fixtures/benchmark-panels/dc21e54-summary-options.json'));
const historicalIds = new Set([
  '20261207T163836Z-rand-m5', '20261207T163841Z-rand-m5',
  '20261206T001158Z-rand-m5', '20261208T073656Z-rand-m5',
  '20261208T073701Z-rand-m5'
]);
const recorded = new Map();
for (const kind of ['hook', 'sqlite']) {
  for (const name of fs.readdirSync('site/reports/benchmark/data').filter(name => name.startsWith(`${kind}-`) && name.endsWith('.json'))) {
    const panel = JSON.parse(fs.readFileSync(`site/reports/benchmark/data/${name}`));
    for (const chart of panel.charts) for (const point of chart.data.points)
      recorded.set(`${point.id}|${point.series}`, point);
  }
}
for (const kind of ['hook', 'sqlite']) {
  const markup = fs.readFileSync(`site/reports/benchmark/${kind}-summary.xhtml`, 'utf8');
  const data = [...markup.matchAll(/<script id="[^"]+" type="application\/json">(.*?)<\/script>/g)].map(m => JSON.parse(m[1]));
  for (let i = 0; i < data.length; i++) {
    for (const point of data[i].points) {
      const source = recorded.get(`${point.id}|${point.series}`);
      assert(source, `missing source panel for ${point.id} ${point.series}`);
      const {status, ceiling, ...observations} = point;
      const {status: sourceStatus, ceiling: sourceCeiling, ...sourceObservations} = source;
      assert.deepStrictEqual(observations, sourceObservations);
      assert.strictEqual(status, sourceStatus === 'MEASURED' ? 'PASS' : sourceStatus);
      if (sourceCeiling !== undefined) assert.strictEqual(ceiling, sourceCeiling);
    }
    const historical = {...data[i], points: data[i].points.filter(point => historicalIds.has(point.id))};
    const actual = option(kind === 'hook' && historical.points.length === 0 ? data[i] : historical);
    if (kind === 'hook' && historical.points.length === 0) {
      const series = data[i].points[0].series;
      assert.deepStrictEqual(actual.series.map(item => item.name), [series, `${series} · Median`]);
      assert.strictEqual(actual.series[0].type, 'candlestick');
      assert.strictEqual(actual.series[1].type, 'scatter');
      assert.deepStrictEqual(actual.series[1].data.map(point => point.value), data[i].points.map(point => point.median));
      continue;
    }
    const reference = kind === 'hook' ? summary.hook[i] : summary.sqlite;
    if (kind === 'hook') {
      reference.legend.data = reference.legend.data.filter(x => x.name.endsWith('-warm'));
      reference.series = reference.series.filter(x => x.name.startsWith(historical.points[0].series));
      reference.series[1].symbolOffset = [0, 0];
      expectedCeilings(reference);
    }
    for (const series of reference.series) for (const point of series.data)
      if (point && point.tooltip) point.tooltip = point.tooltip.replaceAll(' (linear)', '').replaceAll(' (nearest rank)', '');
    assert.deepStrictEqual(actual, reference);
  }
}
"""
        subprocess.run(["node", "-e", script], cwd=ROOT, check=True, timeout=30)

    def test_historical_run_cards(self):
        for kind, stamp, suffix in (
            ("hook", "20261207T163836Z", ""),
            ("sqlite", "20261207T163841Z", ""),
            ("hook", "20261208T073656Z", "-rc"),
            ("sqlite", "20261208T073701Z", "-rc"),
            ("sqlite", "20261206T001158Z", "-untagged"),
        ):
            with self.subTest(kind=kind):
                text = (
                    ROOT / f"site/reports/benchmark/{kind}-{stamp}-rand-m5.xhtml"
                ).read_text()
                start = text.index('<section class="card run">')
                end = text.index("</section>", start) + len("</section>")
                reference = (
                    ROOT
                    / f"tests/fixtures/benchmark-panels/{kind}{suffix}-run-card.xhtml"
                ).read_text()
                reference = reference.replace(" (nearest rank)", "")
                reference = normalize_provenance(reference, kind)
                self.assertEqual(text[start:end], reference)

    def test_tiled_bodies_match_approved_regions(self):
        fixtures = ROOT / "tests/fixtures/benchmark-panels"
        site = ROOT / "site/reports/benchmark"

        def actual(name):
            text = (site / name).read_text()
            text = text[
                text.index("<body") : text.index('<script src="assets/echarts.min.js">')
            ]
            text = re.sub(
                r'<script id="[^"]+" type="application/json">.*?</script>',
                "",
                text,
                flags=re.S,
            )
            return re.sub(r'data-chart="[^"]+"', 'data-chart="CHART"', text)

        def reference(text, kind=""):
            text = re.sub(r'<p class="legend">Chart percentiles.*?</p>', "", text)
            text = text.replace(
                " Historical Monty measurements are original campaign means.", ""
            )
            text = text.replace(" (linear)", "").replace(" (nearest rank)", "")
            text = normalize_provenance(text, kind)
            if kind == "hook":
                text = text.replace(
                    "no latency threshold applies.",
                    "Median latency is compared with configured ceilings.",
                )
            return re.sub(r'data-chart="[^"]+"', 'data-chart="CHART"', text)

        for kind, stamp, suffix, release in (
            ("hook", "20261207T163836Z", "", "v0.5.0"),
            ("sqlite", "20261207T163841Z", "", "v0.5.0"),
            ("hook", "20261208T073656Z", "-rc", "v0.5.0-rc.2"),
            ("sqlite", "20261208T073701Z", "-rc", "v0.5.0-rc.2"),
        ):
            with self.subTest(kind=kind):
                panel = json.loads(
                    (site / f"data/{kind}-{stamp}-rand-m5.json").read_text()
                )
                expected = reference(
                    (fixtures / f"{kind}{suffix}-page-body.html").read_text(), kind
                )
                if kind == "sqlite":
                    expected = re.sub(
                        r'(<p class="intro">).*?(</p></header>)',
                        lambda match: (
                            match.group(1)
                            + html.escape(panel["what_is_tested"])
                            + match.group(2)
                        ),
                        expected,
                        count=1,
                    )
                expected = expected.replace(
                    "<main>\n",
                    f"<main>\n<h2>What is tested</h2><p>{panel['what_is_tested'].replace('no latency threshold applies.', 'Median latency is compared with configured ceilings.') if kind == 'hook' else panel['what_is_tested']}</p>",
                )
                if kind == "sqlite" and suffix == "-rc":
                    untagged = json.loads(
                        (site / "data/sqlite-20261206T001158Z-rand-m5.json").read_text()
                    )
                    source = reference(
                        (fixtures / "sqlite-untagged-page-body.html").read_text(),
                        "sqlite",
                    )
                    content = source[
                        source.index('<section class="card run">') : source.index(
                            "</section>", source.index('<section class="card run">')
                        )
                        + len("</section>")
                    ]
                    expected = expected.replace(
                        "</main>", "<p>Untagged</p>" + content + "</main>"
                    )
                notes = list(panel["run"]["notes"])
                if kind == "sqlite" and suffix == "-rc":
                    notes = list(dict.fromkeys(notes + untagged["run"]["notes"]))
                if notes:
                    note_html = (
                        '<section class="card"><h2>Notes</h2><ul>'
                        + "".join(f"<li>{html.escape(note)}</li>" for note in notes)
                        + "</ul></section>"
                    )
                    expected = expected.replace("</main>", note_html + "</main>")
                self.assertEqual(actual(f"{kind}-benchmark-{release}.html"), expected)

        original = (fixtures / "summary-body.html").read_text()
        sqlite = (fixtures / "sqlite-page-body.html").read_text()
        sqlite_card = re.findall(
            r'<article class="card chart-card">.*?</article>', sqlite, flags=re.S
        )[0]
        cards = re.findall(
            r'<article class="card chart-card">.*?</article>', original, flags=re.S
        )
        warm = []
        for card in cards[2:5]:
            for name in ("monty", "python", "process"):
                card = card.replace(f"{name}-cold + {name}-warm", f"{name}-warm")
            warm.append(card)
        expected = re.sub(
            r'<section class="grid">.*?</section>',
            '<section class="grid">' + sqlite_card + "".join(warm) + "</section>",
            original,
            flags=re.S,
        )
        expected = re.sub(r"<tr><td>monty</td>.*?</tr>", "", expected)
        expected = expected.replace(
            "<td>monty-warm</td><td>0.08 ms</td><td>MEASURED</td>",
            "<td>monty-warm</td><td>0.08 ms</td><td>PASS</td>",
        )
        expected = re.sub(
            r'<li><a href="(?:monty|sqlite)-unavailable.html">.*?</li>', "", expected
        )
        expected = reference(expected).replace(
            "<main>\n",
            "<main>\n<h2>What is tested</h2><p>SQLite write and transaction throughput; cold and warm hook invocations through sc-cron.</p>",
        )
        index = actual("index.html")
        configured_tag = next(
            check["tag"]
            for check in tomllib.loads(
                (ROOT / "release/publish-preflight.toml").read_text()
            )["checks"]
            if check["id"] == "benchmark-pass"
        )
        for kind, row_index in (("sqlite", 0), ("hook", 1)):
            panels = [
                json.loads(path.read_text())
                for path in sorted((site / "data").glob(f"{kind}-*.json"))
            ]
            panel = next(
                candidate
                for candidate in panels
                if candidate["charts"][0]["data"]["points"][0]["release"]
                == configured_tag
            )
            cells = panel["run"]["rows"][row_index]["cells"]
            metric, descriptor = cells[0].split(" / ", 1)
            unit = descriptor.split(" · ", 1)[1]
            expected_row = (
                f"<tr><td>{kind}</td><td>{configured_tag}</td><td>{metric}</td>"
                f"<td>{cells[1]} {unit}</td><td>{cells[-1]}</td>"
                f'<td><a href="{kind}-{configured_tag}.html">Run report</a></td></tr>'
            )
            self.assertIn(expected_row, index)
            report = site / f"{kind}-{configured_tag}.html"
            self.assertTrue(report.is_file())
            self.assertIn(
                f'<li><a href="{kind}-{configured_tag}.html">{kind} · {configured_tag}</a></li>',
                index,
            )
        index = re.sub(r"<tr><td>(?:sqlite|hook)</td>.*?</tr>", "", index)
        expected = re.sub(r"<tr><td>(?:sqlite|hook)</td>.*?</tr>", "", expected)
        index = re.sub(
            rf'<li><a href="(?:sqlite|hook)-{re.escape(configured_tag)}\.html">.*?</li>',
            "",
            index,
        )
        expected = re.sub(
            rf'<li><a href="(?:sqlite|hook)-{re.escape(configured_tag)}\.html">.*?</li>',
            "",
            expected,
        )
        index = re.sub(
            r'<article class="card chart-card">.*?</article>',
            lambda match: (
                ""
                if "python3.11-warm" in match.group()
                or "python3.15-warm" in match.group()
                else match.group()
            ),
            index,
            flags=re.S,
        )
        monty = sorted((site / "data").glob("monty-*.json"))
        self.assertEqual(len(monty), 17)
        for path in monty:
            run = json.loads(path.read_text())
            page = f"monty-{run['run']['title']}.html"
            self.assertIn(f'href="{page}"', index)
            rendered = (site / page).read_text()
            if run["run"]["title"] in {
                "20261028T230213Z-Mac",
                "20261031T225057Z-rand-m5",
                "20261031T225222Z-rand-m5",
                "20261031T230456Z-rand-m5",
                "20261031T230610Z-rand-m5",
            }:
                self.assertIn("sc-compose: sc-compose 1.7.0", rendered)
            self.assertEqual(len(run["run"]["rows"]), 5)
            for row in run["run"]["rows"]:
                for cell in row["cells"]:
                    self.assertIn(html.escape(cell), rendered)
        index = re.sub(r"<tr><td>monty</td>.*?</tr>", "", index)
        index = re.sub(r'<li><a href="monty-[^".]+\.html">.*?</li>', "", index)
        index = index.replace(
            "SQLite throughput, hook invocations through sc-cron, and historical sc-compose hook strategies.",
            "SQLite write and transaction throughput; cold and warm hook invocations through sc-cron.",
        )
        self.assertEqual(index, expected)


if __name__ == "__main__":
    unittest.main()
