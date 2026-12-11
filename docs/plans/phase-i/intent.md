# Phase I intent (hot-fix run-mol-kyq)

Recorded after the fact from the hot-fix plan (run-mol-m93) so the phase report can list deliverables.

| # | Deliverable | Records | Done when |
|---|---|---|---|
| H1 | **monty 1.7:** move monty-invoke to monty 1.7 (no chrono). | ADR-RUN-0202 | Workspace builds and tests pass on monty 1.7. |
| H2 | **rmcp ~3.13:** pin rmcp `~3.13` and remove the #405 `list_tools` workaround. | ADR-RUN-0202 | Template and crates build on rmcp 3.13 without the hand-written `list_tools`. |
| H3 | **sc-cron on jiff/croner:** jiff 1.x and croner 5, `Timestamp = jiff::Timestamp`, chrono removed. | REQ-CRON-0102, REQ-CRON-0105, REQ-CRON-0113..0117 | chrono absent from the lock; sc-cron tests pass. |
| H4 | **workspace 0.6.0:** minor bump with template pins. | REQ-RUN-0301 | All crates and generated-project pins at 0.6.0. |
| H5 | **sc-config write_file (#419):** JSON/YAML/TOML writes in Rust and Python. | REQ-CFG-0013..0016, REQ-CFG-0018, REQ-CFGPY-0003 | `write_file` round-trips each format atomically; Python matches Rust byte for byte. |
