// Run each page's report.js binding against real ECharts (SSR, no DOM) and
// fail on any thrown error. Usage: node benchmark_page_check.js echarts report page...
const fs = require('fs');
const vm = require('vm');
const [echartsPath, reportPath, ...pages] = process.argv.slice(2);
const echarts = require(echartsPath);
const result = {};
for (const page of pages) {
  const html = fs.readFileSync(page, 'utf8');
  const data = html.match(/<script id="report-data" type="application\/json">([\s\S]*?)<\/script>/)[1];
  const count = JSON.parse(data).charts.length;
  const elements = [...Array(count).keys()].map(i => ({dataset: {chart: String(i)}}));
  let drawn = 0;
  const stub = {
    init: () => {
      const chart = echarts.init(null, null, {renderer: 'svg', ssr: true, width: 600, height: 300});
      return {
        setOption: option => {
          for (const series of option.series) {
            for (const point of series.data || []) {
              if (!point || !point.tooltip) continue;
              for (const params of [{data: point}, [{data: point}]]) {
                const tooltip = option.tooltip.formatter(params);
                if (tooltip !== point.tooltip || !tooltip.includes('Release: ') || !tooltip.includes('Time: ')) {
                  throw new Error('Tooltip lost the full release or UTC date');
                }
              }
            }
          }
          chart.setOption(option);
          if (chart.renderToSVGString().includes('<path')) drawn += 1;
          chart.dispose();
        },
        resize() {},
      };
    },
  };
  vm.runInNewContext(fs.readFileSync(reportPath, 'utf8'), {
    document: {getElementById: () => ({textContent: data}), querySelectorAll: () => elements},
    echarts: stub,
    window: {addEventListener() {}},
  });
  result[page] = {charts: count, drawn};
}
console.log(JSON.stringify(result));
