# Requirement: Repository layout: one workspace and its library crates

**Status:** Active  
**Version:** 0.9.0
**Created:** 2026-09-19  
**Last Updated:** 2027-01-01
**Owner:** Rand Lee  

---

## REQ-RUN-0001: Repository layout: one workspace and its library crates

**Status:** Active  

### Requirement Statement

Member table. Amended 2026-10-25 ([ADR-RUN-0012](../../architecture.md)) and in phase-h ([ADR-RUN-0025](../../architecture.md), [ADR-RUN-0026](../../architecture.md)): `sc-storage`, `sc-runtime-db-sqlite`, `sc-invoke`, `monty-invoke` and `sc-cron` are members. Amended 2026-12-19 in phase-j: `sc-runtime-desktop` is a member (`docs/plans/phase-j/plan.md` sprint j-6, PRD-UI-01). Amended 2026-12-23 in phase-l: `sc-script` is a member ([ADR-RUN-0034](../../architecture.md)). Amended 2026-12-24 in phase-l (architect ruling pyr, plan gate run-phase-l.32): the `sc-script` row names `MontyRunner` and `PythonRunner`, and the `sc-storage` row adds the `SqlReader`/`SqlWriter` pair (ADR-RUN-0026). Amended 2026-12-20 (decision run-phase-j.275, records follow `Cargo.toml`): `sc-record-attr`, `sc-runtime-db-sqlx` and `sc-cron-sqlite-tests` are members. Amended 2027-01-01 (bead run-phase-o.2, records follow `Cargo.toml`): `sc-ai` is a member.

| Member path | Crate name | Purpose |
|---|---|---|
| `crates/sc-config` | `sc-config` | JSON config files with environment overrides |
| `crates/sc-transport` | `sc-transport` | UDS/TCP listener and client connector |
| `crates/sc-command` | `sc-command` | response envelope, its `sc_error::error_codes!` codes, REST and MCP conversions (amended 2026-12-27, phase-m, ANC-002, ANC-003: `OpError` is replaced by `sc_error::Error`) |
| `crates/sc-runtime` | `sc-runtime` | daemon assembly: `Daemon::builder()`, `daemon.lock`, `DaemonFixture` |
| `crates/sc-runtime-desktop` | `sc-runtime-desktop` | Tauri plugin: one command `call(op, input)`, a `Bridge` that attaches to or hosts the daemon, and an exit hook |
| `crates/sc-storage` | `sc-storage` | storage contract: `Reader`, `Writer`, `Tx`, `Transactional` and the `SqlReader`/`SqlWriter` raw-SQL pair in `async/` and `sync/` |
| `crates/sc-runtime-db-sqlite` | `sc-runtime-db-sqlite` | rusqlite write actor (atm-core copy); SQLite adapter of `sc-storage` with raw SQL on its transaction |
| `crates/sc-invoke` | `sc-invoke` | `Invoker` trait, registry, process and Python invokers |
| `crates/monty-invoke` | `monty-invoke` | Monty invoker through the `Invoker` trait |
| `crates/sc-script` | `sc-script` | script endpoints: `MontyRunner` (in-process Monty) and `PythonRunner` (embedded CPython through optional pyo3) ([ADR-RUN-0034](../../architecture.md)) |
| `crates/sc-cron` | `sc-cron` | thin async scheduler: schedule table, due-time loop, six commands; runs jobs through registered invokers |
| `crates/sc-config-py` | `sc-config-py` | Python binding of `sc-config`, shipped only as the `sc-config` wheel; [REQ-CFGPY-0001](../../sc-config-py/requirements.md) |
| `crates/sc-record-attr` | `sc-record-attr` | no-op stand-in for the `sc_lint` record attribute until sc-lint-attributes ships it; the one proc-macro crate ([ADR-RUN-0001](../../architecture.md) point 4) |
| `crates/sc-runtime-db-sqlx` | `sc-runtime-db-sqlx` | SQLx adapter of `sc-storage` for PostgreSQL and MySQL |
| `crates/sc-cron-sqlite-tests` | `sc-cron-sqlite-tests` | unpublished: real SQLite integration tests for `sc-cron` |
| `crates/sc-ai` | `sc-ai` | optional AI chat sessions: storage rows, backend adapter trait and `sc-command` operations ([ADR-AI-0001](../../sc-ai/staging/ADR-AI-0001/architecture.md)) |

Notes on the table: `sc-runtime-db-sqlite` is not a store the generated daemon opens and is not a template dependency. The generated daemon may depend on `sc-cron` only through the optional `cron` feature fixed by [REQ-RUN-0301](../../requirements.md); feature-off generated builds do not link it. There is no cron command adapter crate: the cron commands are `sc-cron` methods ([ADR-RUN-0025](../../architecture.md)). `sc-observability` and `sc-observability-otlp` are not workspace members. `examples/spike` is not a member ([REQ-RUN-0376](../REQ-RUN-0376/requirements.md)). Sprint a-5 deleted `crates/sc-command/lint-edge/` when `crates/sc-runtime` landed. `hexide-testing` is published from the hexide repository and used as a crates.io dev-dependency, not a member. Amended 2026-12-27 (phase-m, architect decision D7, ANC-011): the sc-error extension modules `crates/sc-error-http`, `crates/sc-error-cli` and `crates/sc-error-py` are not workspace members: the extension modules live in the randlee/sc-error repository as members of its workspace (D60, D64) and are not in this repository; that each extension module is not a root workspace member is owned by [REQ-SEH-0006](../../sc-error-http/requirements.md), [REQ-SEC-0004](../../sc-error-cli/requirements.md) and [REQ-SEP-0004](../../sc-error-py/requirements.md).

**MUST statements:**

- The root `Cargo.toml` of the repository `randlee/sc-runtime` MUST declare the sc-runtime Cargo workspace.
- The workspace members MUST be exactly the crates of the member table.

**MUST NOT statements:**

- `template/` MUST NOT be a workspace member.
- A workspace `members` glob MUST NOT match `template/`.

### Rationale

Keeping the crates and the template in one repository means a crate API change and the template change that follows it land in one pull request, and template CI can test the template against the crates at the same commit. How a generated project is pointed at the checked-out crates is not decided here: it is the `[patch.crates-io]` question recorded as OPEN in [REQ-RUN-0003](../../requirements.md). Keeping `template/` out of the workspace keeps `cargo build --workspace` working, because the template's Rust files contain `cargo-generate` placeholders and are not valid Rust until rendered.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspect the root `Cargo.toml`: `[workspace] members` is an explicit list of member paths, and that list is exactly the member paths of the member table. `cargo metadata --no-deps --format-version 1` lists those packages and lists no package whose manifest path is under `template/`. Amended 2026-10-25.
- [ ] `cargo build --workspace` run at the repository root exits 0 and compiles no file under `template/`.

### Related Documents

- [REQ-RUN-0375](../REQ-RUN-0375/requirements.md) - repository root paths outside the workspace.
- [REQ-RUN-0376](../REQ-RUN-0376/requirements.md) - `examples/spike` stays outside the workspace.
- [REQ-RUN-0377](../REQ-RUN-0377/requirements.md) - no core crate depends on `sc-cron`.

---

Amended 2026-12-27 (phase-m, version 0.8.0, decisions D60 and D64: the extension modules live in the randlee/sc-error workspace, not in this repository).
Amended 2027-01-01 (version 0.9.0, bead run-phase-o.2: the `sc-ai` row is added; `crates/sc-ai` is a workspace member).
