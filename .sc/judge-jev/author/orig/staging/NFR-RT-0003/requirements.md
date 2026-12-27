# Requirement: Allowed dependencies of the `sc-runtime` crate

**Status:** Active  
**Version:** 1.3.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## NFR-RT-0003: Allowed dependencies of the `sc-runtime` crate

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-004): `sc-error` joins the dependency table with the version requirement `>=0.2.0` (REQ-RUN-0708).

The workspace library set includes `sc-config`, `sc-transport`, `sc-command`,
`sc-runtime`, `sc-runtime-db-sqlite`, and `sc-cron`. This item owns only the list of third-party
dependencies `sc-runtime` is allowed. The workspace-internal edges and the
forbidden edges of all workspace library crates are owned by
[REQ-RUN-0005](../../../requirements.md): among workspace crates `sc-runtime` depends on
`sc-transport` and `sc-command` (each with its `server` feature) and on
`sc-observability-types`, and not on `sc-config`, `sc-cron`, `sc-storage` or a
database adapter crate; `sc-cron` temporarily depends on `sc-command` under
ADR-RUN-0017; and `sc-config`, `sc-transport` and `sc-command` do not depend
on `sc-runtime` or on each other.

Dependency table:

| Dependency | Why it is needed |
|---|---|
| `sc-transport` with `features = ["server"]` | listener binding, the endpoint resolver and the instance-root function |
| `sc-command` with `features = ["server"]` | the axum response and rmcp tool-result conversions of the response envelope, including `GET /health`; temporary canonical port under ADR-RUN-0017 |
| `sc-observability-types` | canonical request lifecycle values; no sink construction or shutdown |
| `axum` | the merged `axum::Router` and serving |
| `http-body-util` | typed classification of MCP body length-limit errors |
| `tokio` | the async runtime and signal handling |
| `utoipa-axum` and `utoipa` | the routes closure returns `utoipa_axum::OpenApiRouter`, and the OpenAPI document is a `utoipa` type |
| `serde` | `DaemonConfig` implements `Deserialize` ([REQ-RT-0015](../REQ-RT-0015/requirements.md)), because the project loads it as `cfg.daemon` through `sc-config` |
| `rmcp` | `.mcp(...)` accepts the concrete `StreamableHttpService` and mounts it as given, except for its cancellation token and allowed hosts ([NFR-RT-0001](../../requirements.md)). This crate does not wrap that type and does not re-export it |
| `tokio-util` | `sync::CancellationToken` in `shutdown_on`, the drain token and rmcp's cancellation token |
| `futures-util` | `StreamExt::take_until` ends project event streams at shutdown ([REQ-RT-0010](../REQ-RT-0010/requirements.md)) |
| `tower-http` with feature `fs` | `ServeDir` and `ServeFile` serve `ui_dir` ([REQ-RT-0013](../REQ-RT-0013/requirements.md)) |
| `sc-error` with version requirement `>=0.2.0` | the error type: `RuntimeError` is declared with `sc_error::error_codes!` and errors cross crates as `sc_error::Error` (NFR-RUN-0009) |

Context for the statements above:

- The edge `sc-runtime -> sc-config` is absent. That `sc-runtime` does not
  load configuration is owned by [REQ-RT-0018](../REQ-RT-0018/requirements.md)
  and [NFR-RT-0006](../NFR-RT-0006/requirements.md).
- `rmcp` is a direct dependency. `.mcp(...)` accepts the concrete rmcp
  service type and mounts it as given. That `sc-runtime` does not wrap that
  type and does not re-export it is owned by
  [NFR-RT-0001](../../requirements.md) and
  [ADR-RUN-0001](../../../architecture.md) point 4.
- `testing::DaemonFixture` sits behind the non-default cargo feature
  `test-util`. A production daemon build does not enable it and does not link
  the fixture. The temporary-directory crate is `tempfile`, an optional
  dependency of `test-util` only. The fixture helper crate is
  `hexide-testing` (crates.io, version `0.2`, feature `tokio`), also an optional normal
  dependency enabled only by `test-util`.
- The ban on `sqlx`, `sc-observability` and `sc-observability-otlp` is shared
  with [NFR-RT-0002](../../requirements.md).
- `sc-runtime` is a dependency of a project's daemon binary and tests. That a
  project's CLI does not depend on it, and the `cargo tree -p cli` check for
  that, are owned by [NFR-RUN-0001](../../../requirements.md). Sprint a-6 runs that
  command.

**MUST statements:**

- The normal dependencies of sc-runtime MUST be exactly the crates listed in the dependency table above.

### Rationale

The CLI must not link Axum, rmcp or sqlx, yet daemon and CLI both use
`sc-transport` and `sc-command`. The repo-level decision
[ADR-RUN-0003](../../../architecture.md) resolves this by putting server-side code
behind a `server` feature that is off by default; `sc-runtime` turns it on
for the daemon side. Whether a generated `daemon` crate also names
`sc-command` with `server` directly is open in
[REQ-RUN-0301](../../../requirements.md). A closed dependency list that matches
what the API actually names lets the boundary linter accept a conforming
crate. The exclusive lock uses `std::fs::File::try_lock` and adds no
third-party dependency.

### Success Criteria

1. `crates/sc-runtime/Cargo.toml` declares `sc-transport` with
   `features = ["server"]` and `sc-command` with `features = ["server"]`.
2. Every entry under `[dependencies]` in `crates/sc-runtime/Cargo.toml` is
   one of: `sc-transport`, `sc-command`, `sc-observability-types`, `axum`, `http-body-util`, `tokio`,
   `tokio-util`, `futures-util`, `tower-http`, `utoipa-axum`, `utoipa`, `serde`, `rmcp`, `sc-error` (version requirement `>=0.2.0`), or optional `tempfile` or
   optional `hexide-testing` (version `0.2`, feature `tokio`), each enabled only by `test-util`. A search of `crates/sc-runtime/src` finds at least one
   `sc_command` use. The criterion fails when that use is absent.
   `cargo tree -p sc-runtime -e normal --prefix none` prints no `tempfile`,
   `tempdir` or `hexide-testing` line. `cargo tree -p sc-runtime -e features --prefix none` shows
   `tempfile` only when `--features test-util` is set.
3. `sc-config` is not declared. A search of `crates/sc-runtime/src` finds no
   `sc_config` item.
4. The boundary manifest under `boundaries/sc-runtime/` records the same
   allowed dependencies under `[dependencies] allowed_dependencies`, and
   `just lint` (which runs `sc-lint-boundary`) is clean.
5. Checks implied by the MUST statement: sc-runtime does not have `sc-config`
   as a normal dependency; sc-runtime does not have `sqlx`,
   `sc-observability` or `sc-observability-otlp` as a normal dependency; and
   sc-runtime does not have `tempfile` or `hexide-testing` as a
   non-optional normal dependency (`tempfile` and `hexide-testing` are each
   optional and enabled only by `test-util`).
6. `scripts/check_observability_dependencies.py` exits 0; it rejects an
   sc-runtime manifest whose `hexide-testing` normal dependency is not
   `{version = "0.2", features = ["tokio"], optional = true}` (directly or
   through the workspace entry) or is enabled by any feature other
   than `test-util`.

---
