# Consumers

A deletion finding must show nothing in these consumers uses the item. "Unused inside sc-runtime" is not evidence (review-rules).

| Consumer | Uses | Evidence source |
|---|---|---|
| Generated projects (every `cargo-generate` render of `template/`) | all published crates the template depends on, every template file, `sc-runtime-ui` when `ui != none` | `template/`, fixture JSON under `tests/` and the template matrix |
| sc-agent | `sc-config` items listed in ADR (crate boundaries table, `docs/architecture.md`): `AppName`, `ConfigError`, `FileSource`, `Layers`, `Resolved`, `Slot`, `Source`, `SourceKind`, `StandardContext`, `StandardLayers`, `ValueSource` | `docs/architecture.md` boundaries table; sc-agent build is the gate |
| sc-config-py | `EnvSource` and the Python binding | `crates/sc-config-py` |
| atm-core | reference implementation for `sc-runtime-db-sqlite` (copied files at `08db61f4`) and the benchmark baseline | `docs/architecture.md` SQLite surface |
| btit (phase-j UI consumer) | the three UI presentations: `sc-runtime-ui`, `sc-runtime-desktop`, MCP App helpers | `docs/plans/phase-j/ui-presentations-prd.md` |
| Agents and automation | JSON CLI, `Envelope`/`OpError` with remediation, MCP tools | `docs/framework-charter.md` agent-first pillars |

Deliberately kept for consumers: see `exception.yaml` (X1 `sc-runtime-db-sqlite`, X2 `CanonicalLog`).

Cannot be checked from this repo: code in projects already generated. Treat every published public item and every template extension point as used unless a record retires it.
