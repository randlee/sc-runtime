# Requirement: Dependencies each crate of the rendered workspace declares

**Status:** Active  
**Version:** 1.10.0
**Created:** 2026-12-19  
**Last Updated:** 2027-01-01
**Owner:** Rand Lee  

---

## REQ-RUN-0354: Dependencies each crate of the rendered workspace declares

**Status:** Active  

### Requirement Statement

This record, REQ-RUN-0355, REQ-RUN-0356 and ADR-RUN-0303 own the crate graph of the rendered workspace. Amended 2026-12-27 (owner, phase-m, ANC-003, ANC-005): service functions return `sc_error::Error`, so `service` depends on `sc-error` directly; sc-runtime does not re-export it. Amended 2026-12-27 (architect ruling pyr under ANC-005, REQ-RUN-0713): every generated crate that defines an error type or has a fallible public function lists `sc-error` directly: `api-types`, `schema`, each store, the adaptor, `service`, `daemon` and `cli`; `desktop` has neither and does not. Amended 2026-12-27 (phase-m, ANC-010, REQ-RUN-0709): `cli` also lists the extension module `sc-error-cli`, through which it maps a failure to its exit code and stderr output. Amended 2026-12-27 (phase-m pass 4, decision D38): `service` keeps its `sc-command` edge only when `script_endpoints` is true, because only its script code uses an `sc-command` item other than `OpError`. Amended 2027-01-01 (bead run-phase-o.2, records follow the template): when `ai` is true, `daemon` declares `sc-ai` as an optional dependency enabled by its `ai` feature. The dependency table:

| Crate | Required dependencies | Why it is a separate crate |
|---|---|---|
| `<project>-api-types` | `serde`, `schemars`, `utoipa`, `sc-error` (ANC-005); `clap` behind its `cli` feature (REQ-RUN-0345) | shared by `daemon` and `cli`, so both compile against the same structs and no client code generator is needed |
| `<project>-schema`, when the layout has a store | `sc-error` (ANC-005) | row structs |
| each `<project>-store-*` the layout renders | `store-sqlite`: `sc-runtime-db-sqlite` and `sc-storage`; `store-postgres` and `store-mysql`: `sc-runtime-db-sqlx` and `sqlx` with that engine's feature, and `sc-storage`; each also `sc-error` (ANC-005) | one crate per engine, each bound through one `sc-storage` adapter (ADR-RUN-0301 point 1, amended 2026-12-07) |
| `<project>-store-adaptor`, on a two-store layout | `<project>-schema`, the store crates whose rows it moves, and `sc-error` (ANC-005) | moves rows between those stores |
| `<project>-service` | `<project>-api-types`; the adaptor on a two-store layout, or that one store on a one-store layout; `sc-error` (ANC-005), for `sc_error::Error` and its own `sc_error::error_codes!`; `sc-script`, `sc-command` with its default features, `sc-config` and `sc-observability-types`, when `script_endpoints` is true | the code path to SQL of the Rust operations, called by REST handlers and MCP tools; Python scripts also open their own SQLite connection (ADR-RUN-0303) |
| `<project>-daemon` | `<project>-service`, `<project>-api-types`, `sc-runtime`, `sc-config`, `sc-transport`, `sc-observability`, `sc-observability-types` and `sc-error` (ANC-005); `sc-command` with its `server` feature; optional `sc-cron` behind generated feature `cron`; optional `sc-ai` behind generated feature `ai`, when `ai` is true; `sc-script`, when `script_endpoints` is true | owns the wiring and the full-observability composition root; optional cron is embedding policy |
| `<project>-cli` | `<project>-api-types`, `sc-transport`, `sc-command`, `sc-config`, `sc-error` (ANC-005), `sc-error-cli` (ANC-010) | thin HTTP client |
| `<project>-desktop`, when `ui` is `web-desktop` | the `<project>-daemon` library (`daemon::endpoint`, `daemon::start`), `sc-runtime-desktop`, `tauri`; `tauri-build` as a build dependency | desktop shell that runs the same application assembly as the daemon (ADR-RUN-0303 point 1, amended 2026-12-19) |
| `<project>-pyext`, when `python_wheel` is true (deferred, not in phase l) | `pyo3` | the wheel crate that maturin builds and Python script endpoints import (REQ-RUN-0386); deferred |

When `ui` is `web-desktop`, `<project>-daemon` also takes `sc-runtime-desktop` as a dev-dependency, because the bridge parity test lives in the `daemon` crate (ADR-RUN-0303 point 9). Amended 2026-10-25. A one-store layout has no adaptor row. A no-database layout has no schema row, no store row, and no adaptor row, and `service` depends on `<project>-api-types` and `sc-error` only, plus `sc-script`, `sc-command`, `sc-config` and `sc-observability-types` when `script_endpoints` is true. The `<project>-pyext` manifest states the licence answer, as REQ-RUN-0360 requires of every generated crate. Amended 2026-12-23 in phase-l (architect ruling R13): `service` and `daemon` gain the `sc-script` edge under `script_endpoints`, and the `pyext` row is added for `python_wheel`; `service` also gains `sc-config` and `sc-observability-types` under `script_endpoints` (architect rulings R17 and REQ-SCR-0004); the api-types package is named `<project>-api-types`, as REQ-RUN-0384 and the shipped template name it.

**MUST statements:**

- Each crate in the dependency table MUST declare, as a direct dependency in its `Cargo.toml`, every crate the table lists for it under the rendered layout.

### Rationale

The sc-runtime design's dependency table omits three of these edges. They follow from its own code: service functions return `sc_error::Error`, which the template declares its codes for with `sc-error` directly (ANC-005); `daemon` handlers name `Envelope<T>`, call `into_mcp()`, and take `api-types` structs as input. When `script_endpoints` is true, `service` takes `sc-command` directly because its script code names `sc_command::observability::SharedCanonicalLog`, the logger app object; REQ-RUN-0355 forbids `service` a dependency on `sc-runtime`, so a re-export from `sc-runtime` cannot reach it. Without script endpoints `service` uses no `sc-command` item: its only other use, `ErrorKind`, builds an `OpError`, which `sc_error::Error` replaces, and operation registration is in `daemon` (REQ-RUN-0302). The daemon takes `sc-command` directly with `features = ["server"]` because `sc-runtime` does not re-export it. The daemon takes `sc-observability-types` directly because its composition root names `SharedCanonicalLog`; reaching the types crate only transitively through the full logger is not sufficient for a public Rust signature. Script operations are ordinary operations: one `service` function runs the script, so `service` needs `sc-script`; the template passes the app's config and logger to scripts as app objects, so `service` needs `sc-config` and `sc-observability-types`; and the daemon registers the script endpoints, so it needs `sc-script` too (ADR-RUN-0034, phase-l ANC-003). Amended 2026-12-24 by the owner's recut 3 and its addendum: sc-script defines no config or log API, and the edges to `sc-config` and `sc-observability-types` now come from the template passing its config and logger as app objects. The owner approved a consumer wheel: "we can do both in mvp if it doesn't take a lot of additional work" (ANC-010). Deferred 2026-12-24 (not in phase l; architect ruling pyr, plan gate run-phase-l.48): `python_wheel`, `<project>-pyext` and maturin are deferred with REQ-RUN-0386 and sprint wh. The `pyext` acceptance criterion is removed until then. Amended 2026-12-24 (plan gate run-phase-l.48): the `service` row no longer calls itself the single code path to SQL, because a Python script opens its own driver connection (ADR-RUN-0034 point 7).

### Success Criteria

**Acceptance Criteria:**

- [ ] For each answers file in `wizard/fixtures/`, each rendered crate's `Cargo.toml` names every dependency the dependency table lists for it under that layout.
- [ ] A rendered daemon manifest names `sc-config`, `sc-transport`, `sc-command` with `server`, `sc-runtime`, `sc-observability`, and `sc-observability-types` directly.
- [ ] A rendered `service` manifest names `sc-error` with the version requirement `>=0.2.0`.
- [ ] The rendered `api-types`, `schema`, store, adaptor, `daemon` and `cli` manifests name `sc-error`; the rendered `desktop` manifest does not.
- [ ] A rendered `cli` manifest names `sc-error-cli`.
- [ ] A two-store layout's adaptor depends on those stores. A one-store layout's `service` depends on that store.
- [ ] With `script_endpoints` true, the rendered `service` and `daemon` manifests name `sc-script`.
- [ ] With `script_endpoints` true, the rendered `service` manifest names `sc-config` and `sc-observability-types`.
- [ ] With `ai` true, the rendered `daemon` manifest names `sc-ai` as an optional dependency and its `ai` feature enables `dep:sc-ai`.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0355
- REQ-RUN-0356
- REQ-RUN-0357
- REQ-RUN-0386

### Implementation Notes

The generated daemon crate defines `AppConfig`. The CLI loads only its own client-side configuration and does not depend on the daemon crate for that type.

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19. These records do not yet import, so they are listed here rather than under Related: REQ-RUN-0345 ([file](../REQ-RUN-0345/requirements.md)); ADR-RUN-0301 and ADR-RUN-0303 ([docs/architecture.md](../../architecture.md)).
