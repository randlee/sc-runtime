/* Bind precomputed JSON options only. No statistics, filtering, or derived UI. */
(() => {
  const page = JSON.parse(document.getElementById('report-data').textContent);
  const charts = [];
  document.querySelectorAll('[data-chart]').forEach(element => {
    const chart = echarts.init(element, null, {renderer:'svg'});
    const option = page.charts[element.dataset.chart].option;
    option.tooltip.formatter = params => (Array.isArray(params) ? params[0] : params)?.data?.tooltip ?? "";
    chart.setOption(option);
    charts.push(chart);
  });
  window.addEventListener('resize', () => charts.forEach(chart => chart.resize()));
})();
