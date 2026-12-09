/* Build chart options from each panel's measured data. */
(function (root) {
  function escape(value) {
    return String(value ?? '').replace(/[&<>"']/g, ch => ({'&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#x27;'}[ch]));
  }
  function option(data) {
    const points = data.points, sqlite = data.unit === 'row writes/s', scale = sqlite ? 1000 : 1;
    const labels = [...new Set(points.map(p => p.label))];
    const names = [...new Set(points.map(p => p.series))];
    const separated = !sqlite && names.length === 2 && names.some(n => n.endsWith('-cold')) && names.some(n => n.endsWith('-warm'));
    const series = [], legend = [], lows = [], highs = [];
    const fmt = value => value == null ? 'unavailable' : (sqlite ? Math.round(value).toLocaleString('en-US') : value.toFixed(2));
    names.forEach((name, index) => {
      const color = ['#376bb2', '#07856e'][names.length === 1 && name.endsWith('-warm') ? 1 : index % 2];
      const records = labels.map(label => points.find(p => p.label === label && p.series === name));
      const first = records.find(Boolean);
      const values = [], medians = [];
      records.forEach(p => {
        if (!p) { values.push(null); medians.push(null); return; }
        const tooltip = [p.id, `Release: ${p.release}`, `Time: ${p.time}`, `${name} · ${data.unit}`,
          `Median: ${fmt(p.median)}`, `Chart p1: ${fmt(p.p1)}`, `Chart p10: ${fmt(p.p10)}`,
          `Chart p90: ${fmt(p.p90)}`, `Chart p99: ${fmt(p.p99)}`, `Aggregate p99: ${fmt(p.aggregate_p99)}`,
          `Mean: ${fmt(p.mean)}`, `${p.ceiling != null ? 'Ceiling' : 'Floor'}: ${fmt(p.ceiling ?? p.floor)}`, p.status].map(escape).join('<br>');
        const tint = p.status === 'FAIL' ? '#be394b' : color;
        values.push({value: [p.p10 / scale, p.p90 / scale, p.p1 / scale, p.p99 / scale], tooltip,
          itemStyle: {color: tint, color0: tint, borderColor: tint, borderColor0: tint, borderWidth: 1}});
        medians.push({value: p.median / scale, tooltip}); lows.push(p.p1 / scale); highs.push(p.p99 / scale);
      });
      const spaced = entries => separated ? entries.flatMap(v => Array.from({length: 11}, (_, slot) => slot === 4 + index ? v : '-')) : entries;
      const item = {name, type: 'candlestick', data: spaced(values), yAxisIndex: 0,
        itemStyle: {color, color0: color, borderColor: color, borderColor0: color, borderWidth: 1},
        barWidth: 16, barGap: '20%', symbolSize: 7, connectNulls: false};
      const threshold = first.ceiling ?? first.floor;
      if (threshold != null) {
        const level = threshold / scale; lows.push(level); highs.push(level);
        item.markLine = {symbol: 'none', silent: true, label: {formatter: first.ceiling != null ? 'ceiling' : 'floor', position: 'insideEndTop'},
          lineStyle: {type: 'dashed', color}, data: [{yAxis: level}]};
      }
      series.push(item, {name: `${name} · Median`, type: 'scatter', data: spaced(medians), yAxisIndex: 0,
        symbolSize: 7, symbolOffset: [separated ? 0 : (names.length === 2 ? (index === 0 ? -9.6 : 9.6) : 0), 0], itemStyle: {color: '#182d44'}});
      legend.push({name, itemStyle: {color, borderWidth: 0}});
    });
    const yAxis = {type: 'value', name: data.unit, axisLabel: {hideOverlap: true, showMinLabel: false},
      nameTextStyle: {align: 'left', fontSize: 11}, splitLine: {lineStyle: {color: '#edf0f4'}}};
    if (sqlite && lows.length) {
      const pad = Math.max((Math.max(...highs) - Math.min(...lows)) * .15, 1);
      const low = Math.max(0, Math.min(...lows) - pad), high = Math.max(...highs) + pad;
      const target = (high - low) / 4, magnitude = 10 ** Math.floor(Math.log10(target));
      const step = [1, 2, 2.5, 5, 10].map(n => n * magnitude).find(n => n >= target);
      Object.assign(yAxis, {min: Math.floor(low / step) * step, max: Math.ceil(high / step) * step, interval: step});
      yAxis.axisLabel.formatter = '{value}k';
    }
    return {animation: false, legend: {data: legend, top: 0, textStyle: {fontSize: 10}},
      grid: {left: 68, right: 20, top: 60, bottom: 72}, tooltip: {trigger: 'axis', confine: true},
      xAxis: {type: 'category', data: separated ? labels.flatMap(label => ['', '', '', '', label, '', '', '', '', '', '']) : labels, axisLabel: {hideOverlap: true, interval: separated ? 0 : 'auto', rotate: 45, fontSize: 10}}, yAxis, series};
  }
  if (typeof module !== 'undefined') module.exports = {option};
  if (typeof document === 'undefined') return;
  const charts = [];
  document.querySelectorAll('[data-chart]').forEach(element => {
    const data = JSON.parse(document.getElementById(element.dataset.chart).textContent);
    const settings = option(data);
    settings.tooltip.formatter = params => { const hit = (Array.isArray(params) ? params : [params]).find(p => p.data && p.data.tooltip); return hit ? hit.data.tooltip : ''; };
    const chart = root.echarts.init(element, null, {renderer: 'svg'}); chart.setOption(settings); charts.push(chart);
  });
  root.addEventListener('resize', () => charts.forEach(chart => chart.resize()));
})(typeof window === 'undefined' ? globalThis : window);
