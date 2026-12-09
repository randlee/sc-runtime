# Benchmark report data and pages

This directory holds the JSON report data, page JSON and rendered HTML for
the hook and SQLite campaigns. The initial pages were generated with
`python3 scripts/reports/benchmark/convert.py` (removed in `a6534cc`) and
`python3 scripts/reports/benchmark/render.py`. Historical source campaigns,
their original HTML pages and raw SQLite samples remain in Git history. The
report data and pages
first landed in commits `8cf2ebc` and `dc21e54` on 2026-12-08. The source
campaigns identify measured commits and dates for each run on
`atmbench@rand-m5`. New runs write report-shaped JSON directly through
`scripts/benchmark/report_data.py` and render it with
`python3 scripts/reports/benchmark/render.py`. The generated files let readers
inspect the published medians, recorded distribution values, provenance and
pass/fail verdicts without rerunning the controlled-host benchmarks. The retained
report JSON contains aggregate hook values and per-run SQLite medians, without
hook call samples or SQLite per-interval rates. The retired
derived report revisions remain in Git history; revision 4 is the current
report JSON for each retained campaign. The older Monty campaign data and
pages also remain in Git history, without a current report page.
