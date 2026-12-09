# Benchmark report data and pages

This directory holds the JSON report data, page JSON and rendered HTML for
the hook and SQLite campaigns. The initial pages were generated with
`python3 scripts/reports/benchmark/convert.py` and
`python3 scripts/reports/benchmark/render.py`; the source campaigns are in
`site/reports/benchmark-{hook,sqlite}/`, with raw SQLite samples under
`docs/benchmarks/phase-h/sqlite-write-results/`. The report data and pages
first landed in commits `8cf2ebc` and `dc21e54` on 2026-12-08. The source
campaigns identify measured commits and dates for each run on
`atmbench@rand-m5`. New runs write report-shaped JSON directly through
`scripts/benchmark/report_data.py` and render it with
`python3 scripts/reports/benchmark/render.py`. The generated files let readers
inspect the published medians, distributions, provenance and pass/fail
verdicts without rerunning the controlled-host benchmarks. Earlier report
revisions remain beside the migrated revision so their values can be checked
against the retained source campaigns.
