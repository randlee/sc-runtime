/* Charts and table values share the same committed JSON supplied to sc-compose. */
(() => {
  'use strict';
  const reports = JSON.parse(document.getElementById('report-data').textContent);
  const view = window.benchmarkView;
  const number = n => n == null ? '—' : new Intl.NumberFormat('en-US', {maximumFractionDigits: 2}).format(n);
  const rate = n => n == null ? '—' : new Intl.NumberFormat('en-US', {maximumFractionDigits:0}).format(n);
  const compact = n => Math.abs(n) >= 1000 ? `${number(n/1000)}k` : number(n);
  const escape = v => String(v ?? 'Unavailable').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  const value = stats => stats.median ?? stats.mean;
  const passColor = verdict => verdict === 'FAIL' ? '#c34252' : '#087d63';
  const label = report => report.provenance.benchmark_tag?.replace('benchmark-', '') || report.provenance.utc.slice(0,10);
  const charts = [];
  reports.sort((a,b) => a.provenance.utc.localeCompare(b.provenance.utc));
  const latest = new Map();
  for (const report of reports) latest.set(report.provenance.benchmark, report);
  document.querySelectorAll('[data-number]').forEach(el => el.textContent = number(Number(el.dataset.number)));
  const sql = latest.get('sqlite');
  if (sql && document.getElementById('scorecards')) {
    const write = sql.metrics.find(m=>m.id==='write');
    const transaction = sql.metrics.find(m=>m.id==='transaction');
    const cards = [
      ['Write / row writes per second', rate(write.sides['sc-runtime'].aggregates.median), write.verdict],
      ['Transaction / row writes per second', rate(transaction.sides['sc-runtime'].aggregates.median), transaction.verdict],
      ['Write vs reference', `${number(write.sides['sc-runtime'].aggregates.median/write.sides['atm-core'].aggregates.median)}×`, 'PASS'],
      ['Latest measured release', label(sql), sql.verdict]
    ];
    document.getElementById('scorecards').innerHTML = cards.map(([title,n,status])=>`<div class="score"><div class="label">${escape(title)}</div><div class="value ${status.toLowerCase()}">${escape(n)}</div><small>${escape(status)} · ${escape(sql.provenance.utc.slice(0,10))}</small></div>`).join('');
  }
  const histories = new Map();
  for (const report of reports) for (const metric of report.metrics) {
    const key = `${report.provenance.benchmark}/${metric.id}`;
    if (!histories.has(key)) histories.set(key, []);
    histories.get(key).push({report,metric});
  }
  const tooltip = entries => {
    const point = entries.find(p=>p.data?.original)?.data?.original;
    if (!point) return '';
    const {report,metric,side,stats} = point;
    const runs = metric.sides[side].runs;
    return `<strong>${escape(label(report))} · ${escape(metric.id)}</strong><br>${escape(side)} · ${escape(report.provenance.benchmark==='sqlite'?'row writes/s':metric.unit)}<br>Median ${number(stats.median)} · p99 ${number(stats.p99)}<br>Mean ${number(stats.mean)} · σ ${number(stats.sigma)}<br>Min ${number(stats.min)} · max ${number(stats.max)}<br>Floor ${number(metric.floor)} · ${escape(metric.verdict)}${runs.length ? '<hr>'+runs.map(r=>`Run ${r.repetition+1}: ${number(r.value)} · ${r.interval_count} intervals · ${r.errors} errors`).join('<br>') : ''}`;
  };
  function plot(element, history, spark=false, onlySide=null) {
    const chart = echarts.init(element, null, {renderer:'svg'});
    charts.push(chart);
    const sqlite = history[0].report.provenance.benchmark === 'sqlite';
    const names = spark && onlySide ? [onlySide] : sqlite ? ['sc-runtime','atm-core'] : [...new Set(history.flatMap(p=>Object.keys(p.metric.sides)))];
    const series = [];
    for (const side of names) {
      const points = history.map(({report,metric})=> {
        const stats = metric.sides[side]?.aggregates;
        if (!stats) return null;
        const original = {report,metric,side,stats};
        const color = side === 'atm-core' ? '#99a8ba' : passColor(metric.verdict);
        const y = value(stats);
        return {value:sqlite && !spark ? [stats.mean-stats.sigma,stats.mean+stats.sigma,stats.min,stats.p99] : y,
          original,itemStyle:{color,color0:color,borderColor:color,borderColor0:color}};
      });
      series.push({name:side,xAxisIndex:sqlite&&!spark&&side==='atm-core'?1:0,yAxisIndex:sqlite&&!spark&&side==='atm-core'?1:0,type:sqlite && !spark ? 'candlestick':'line',data:points,
        symbol:'circle',symbolSize:spark?3:7,showSymbol:!spark || history.length===1,
        connectNulls:false,lineStyle:{width:2},itemStyle:{color:side==='atm-core'?'#99a8ba':sqlite?'#087d63':'#376bc6',color0:'#087d63',borderWidth:0,borderColor:'#087d63',borderColor0:'#087d63'},
        barWidth:16,barGap:'12%'});
      if (sqlite && !spark) series.push({name:side+' median',type:'scatter',symbolSize:7,z:5,symbolOffset:[0,0],xAxisIndex:side==='atm-core'?1:0,yAxisIndex:side==='atm-core'?1:0,
        itemStyle:{color:side==='atm-core'?'#596a80':'#132b40'},
        data:history.map(({report,metric})=>({value:metric.sides[side].aggregates.median,
          original:{report,metric,side,stats:metric.sides[side].aggregates}}))});
    }
    const floor = history[0].metric.floor;
    if (floor != null && !spark) series[0].markLine={silent:true,symbol:'none',label:{formatter:`Floor ${compact(floor)}`,color:'#7e8793',position:'insideEndTop'},lineStyle:{type:'dashed',width:1,color:'#aeb7c2'},data:[{yAxis:floor}]};
    const axisLabels=history.map(p=>label(p.report));
    const xAxis={type:'category',data:axisLabels,show:!spark,axisTick:{show:false},axisLine:{lineStyle:{color:'#dce4ec'}},axisLabel:{color:'#627289',fontSize:11,interval:'auto',hideOverlap:true,formatter:txt=>/^20[0-9]{2}-/.test(txt)?new Date(txt+'T00:00:00Z').toLocaleDateString('en-US',{month:'short',day:'numeric',timeZone:'UTC'}):txt}};
    const axis={type:'value',show:!spark,min:spark?'dataMin':0,axisLabel:{formatter:compact,color:'#627289',fontSize:11,showMinLabel:false,showMaxLabel:false},splitLine:{lineStyle:{color:'#edf0f3'}},name:spark?'':history[0].metric.unit,nameTextStyle:{color:'#627289',fontSize:11,align:'left'},nameGap:12};
    let grids=spark?{left:2,right:2,top:4,bottom:4}:{left:58,right:20,top:26,bottom:48};
    let xAxes=xAxis,yAxes=axis;
    if(sqlite&&!spark){
      grids=[{left:58,right:20,top:48,height:'49%'},{left:58,right:20,top:'77%',height:'12%'}];
      xAxes=[{...xAxis,gridIndex:0},{...xAxis,gridIndex:1,show:false}];
      yAxes=['sc-runtime','atm-core'].map((side,i)=>{
        const low=Math.min(...history.map(p=>p.metric.sides[side].aggregates.min),...(i===0?[floor]:[]));
        const high=Math.max(...history.map(p=>p.metric.sides[side].aggregates.p99));
        const pad=Math.max((high-low)*.15,1000);
        return {...axis,gridIndex:i,min:Math.max(0,Math.floor((low-pad)/1000)*1000),max:Math.ceil((high+pad)/1000)*1000,splitNumber:i===0?4:2,name:i===0?'sc-runtime · row writes/s':'atm-core reference · own scale'};
      });
    }
    chart.setOption({animation:false,color:['#376bc6','#8e9db1','#8a65b5'],
      aria:{enabled:true,description:`${history[0].metric.id}: ${history[0].metric.unit} across retained campaigns`},
      legend:sqlite&&!spark?{top:0,data:[{name:'sc-runtime',itemStyle:{color:'#087d63',borderWidth:0}},{name:'atm-core',itemStyle:{color:'#99a8ba',borderWidth:0}}],textStyle:{fontSize:11,color:'#627289'}}:undefined,
      grid:grids,
      tooltip:spark?{show:false}:{trigger:'axis',confine:true,formatter:tooltip,textStyle:{fontSize:12},extraCssText:'max-height:390px;overflow:auto;max-width:360px'},
      xAxis:xAxes,yAxis:yAxes,series});
  }

  const chartContainer = document.getElementById('charts');
  for (const [key, history] of [...histories].sort((a,b)=>({sqlite:0,hook:1,monty:2}[a[0].split('/')[0]]-({sqlite:0,hook:1,monty:2}[b[0].split('/')[0]])))) {
    const card = document.createElement('article');card.className='card chart-card';
    card.innerHTML=`<div class="chart-label"><h3>${escape(key.replace('/',' / '))}</h3><span class="chart-headline">${history[0].report.provenance.benchmark==='sqlite'?rate(history.at(-1).metric.sides['sc-runtime'].aggregates.median):number(value(Object.values(history.at(-1).metric.sides)[0].aggregates))}</span><small>${escape(history[0].metric.direction)} is better</small></div><div class="metric-chart ${history[0].report.provenance.benchmark==='sqlite'?'sqlite-chart':''}" role="img" aria-label="${escape(key)} measurement history"></div>`;
    chartContainer.appendChild(card);plot(card.querySelector('.metric-chart'), history);
  }
  const table = document.getElementById('metric-table');
  if (table) {
    let rows = '';
    for (const [benchmark,report] of [...latest].sort((a,b)=>({sqlite:0,hook:1,monty:2}[a[0]]-({sqlite:0,hook:1,monty:2}[b[0]])))) for (const metric of report.metrics) for (const [side,record] of Object.entries(metric.sides)) {
      const s=record.aggregates;
      rows += `<tr><td>${escape(benchmark)} / ${escape(metric.id)}<br><small>${escape(benchmark==='sqlite'?'row writes/s':metric.unit)}</small></td><td>${escape(side)}</td>${['median','mean','p99','sigma','min'].map(k=>`<td>${benchmark==='sqlite'?rate(s[k]):number(s[k])}</td>`).join('')}<td>${number(metric.floor)}</td><td><span class="badge ${metric.verdict.toLowerCase()}">${side==='atm-core'?'REFERENCE':escape(metric.verdict)}</span></td>${view.variant==='c'?`<td><span class="spark" data-key="${escape(benchmark+'/'+metric.id)}" data-side="${escape(side)}"></span></td>`:''}</tr>`;
    }
    table.innerHTML=`<table><thead><tr><th>Case / unit</th><th>Side</th><th>Median</th><th>Mean</th><th>p99</th><th>σ</th><th>Min</th><th>Floor</th><th>Result</th>${view.variant==='c'?'<th>Trend</th>':''}</tr></thead><tbody>${rows}</tbody></table>`;
    document.querySelectorAll('.spark').forEach(el=>plot(el,histories.get(el.dataset.key),true,el.dataset.side));
  }
  const descriptions = document.getElementById('descriptions');
  if (descriptions) for (const [benchmark,report] of [...latest].sort((a,b)=>({sqlite:0,hook:1,monty:2}[a[0]]-({sqlite:0,hook:1,monty:2}[b[0]])))) {
    const section = document.createElement('div');section.className='description';
    section.innerHTML=`<h3>${escape(benchmark)}</h3><div><p>${escape(report.description)}</p><div class="provenance"><dl><dt>Source / tag</dt><dd>${escape(report.provenance.measured_commit)}<br>${escape(report.provenance.benchmark_tag)}</dd><dt>UTC / host</dt><dd>${escape(report.provenance.utc)} · ${escape(report.provenance.host)} / ${escape(report.provenance.account)}</dd><dt>Build</dt><dd>${escape(report.provenance.toolchain?.split('\n')[0])} · ${escape(report.provenance.profile)}</dd><dt>Harness</dt><dd>${escape(report.provenance.harness)}</dd><dt>Reference</dt><dd>${escape(report.provenance.references['atm-core'])}</dd></dl></div>${report.limitations.length?`<details><summary>Comparison limits</summary><ul>${report.limitations.map(l=>`<li>${escape(l)}</li>`).join('')}</ul></details>`:''}</div>`;
    descriptions.appendChild(section);
  }
  const archive = document.getElementById('archive');
  if (archive) archive.innerHTML=`<table><thead><tr><th>Campaign / UTC</th><th>Benchmark</th><th>Verdict</th><th>Source / tag</th><th>Host / account</th><th>Data</th></tr></thead><tbody>${[...reports].reverse().map(r=>`<tr><td><a href="${view.linkPrefix+escape(r.page_path)}">${escape(r.provenance.campaign_id)}</a><br><small>${escape(r.provenance.utc)}</small></td><td>${escape(r.provenance.benchmark)}</td><td class="${r.verdict.toLowerCase()}">${escape(r.verdict)}</td><td title="${escape(r.provenance.measured_commit)}">${escape(r.provenance.measured_commit.slice(0,7))}<br><small>${escape(r.provenance.benchmark_tag)}</small></td><td>${escape(r.provenance.host)}<br><small>${escape(r.provenance.account)}</small></td><td><a href="${view.linkPrefix+escape(r.data_path)}">JSON</a></td></tr>`).join('')}</tbody></table>`;
  window.addEventListener('resize',()=>charts.forEach(chart=>chart.resize()));
})();
