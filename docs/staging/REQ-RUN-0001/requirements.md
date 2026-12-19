# Requirement: Repository layout: one workspace and its library crates

**Status:** Active  
**Version:** 0.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0001: Repository layout: one workspace and its library crates

**Status:** Active  

### Requirement Statement

Member table. Amended 2026-10-25 ([ADR-RUN-0012](../../architecture.md)) and in phase-h ([ADR-RUN-0025](../../architecture.md), [ADR-RUN-0026](../../architecture.md)): `sc-storage`, `sc-runtime-db-sqlite`, `sc-invoke`, `monty-invoke` and `sc-cron` are members. Amended 2026-12-19 in phase-j: `sc-runtime-desktop` is a member (`docs/plans/phase-j/plan.md` sprint j-6, PRD-UI-01).

| Member path | Crate name | Purpose |
|---|---|---|
| `crates/sc-config` | `sc-config` | JSON config files with environment overrides |
| `crates/sc-transport` | `sc-transport` | UDS/TCP listener and client connector |
| `crates/sc-command` | `sc-command` | response envelope, `OpError`, REST and MCP conversions |
| `crates/sc-runtime` | `sc-runtime` | daemon assembly: `Daemon::builder()`, `daemon.lock`, `DaemonFixture` |
| `crates/sc-runtime-desktop` | `sc-runtime-desktop` | Tauri plugin: one command `call(op, input)`, a `Bridge` that attaches to or hosts the daemon, and an exit hook |
| `crates/sc-storage` | `sc-storage` | storage contract: `Reader`, `Writer`, `Tx`, `Transactional` in `async/` and `sync/` |
| `crates/sc-runtime-db-sqlite` | `sc-runtime-db-sqlite` | rusqlite write actor (atm-core copy); SQLite adapter of `sc-storage` with raw SQL on its transaction |
| `crates/sc-invoke` | `sc-invoke` | `Invoker` trait, registry, process and Python invokers |
| `crates/monty-invoke` | `monty-invoke` | Monty invoker through the `Invoker` trait |
| `crates/sc-cron` | `sc-cron` | thin async scheduler: schedule table, due-time loop, six commands; runs jobs through registered invokers |
| `crates/hexide-testing` | `hexide-testing` | test tools: one hang guard, virtual time, guarded waits, declared child environments |
| `crates/sc-config-py` | `sc-config-py` | Python binding of `sc-config`, shipped only as the `sc-config` wheel; [REQ-CFGPY-0001](../../sc-config-py/requirements.md) |

Notes on the table: `sc-runtime-db-sqlite` is not a store the generated daemon opens and is not a template dependency. The generated daemon may depend on `sc-cron` only through the optional `cron` feature fixed by [REQ-RUN-0301](../../requirements.md); feature-off generated builds do not link it. There is no cron command adapter crate: the cron commands are `sc-cron` methods ([ADR-RUN-0025](../../architecture.md)). `sc-observability` and `sc-observability-otlp` are not workspace members. `examples/spike` is not a member ([REQ-RUN-0376](../REQ-RUN-0376/requirements.md)). Sprint a-5 deleted `crates/sc-command/lint-edge/` when `crates/sc-runtime` landed.

**MUST statements:**

- The repository `randlee/sc-runtime` MUST contain one Cargo workspace, declared in the root `Cargo.toml`.
- The workspace members MUST be exactly the crates of the member table.

**MUST NOT statements:**

- `template/` MUST NOT be a workspace member.
- A workspace `members` glob MUST NOT match `template/`.

### Rationale

Keeping the crates and the template in one repository means a crate API change and the template change that follows it land in one pull request, and template CI can test the template against the crates at the same commit. How a generated project is pointed at the checked-out crates is not decided here: it is the `[patch.crates-io]` question recorded as OPEN in [REQ-RUN-0003](../../requirements.md). Keeping `template/` out of the workspace keeps `cargo build --workspace` working, because the template's Rust files contain `cargo-generate` placeholders and are not valid Rust until rendered.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspect the root `Cargo.toml`: `[workspace] members` is the glob `crates/*`. A missing directory is not a member. At the close of sprint `b-1` the glob resolves to `crates/sc-config`, `crates/sc-transport`, `crates/sc-command`, `crates/sc-runtime`, and `crates/sc-runtime-db-sqlite`. Sprint `b-3` adds `crates/sc-cron` and does not edit `Cargo.toml`. The member set is the crates in the member table. `cargo metadata --no-deps --format-version 1` lists those packages and lists no package whose manifest path is under `template/`. Amended 2026-10-25.
- [ ] `cargo build --workspace` run at the repository root exits 0 and compiles no file under `template/`.

### Related Documents

- [REQ-RUN-0375](../REQ-RUN-0375/requirements.md) - repository root paths outside the workspace.
- [REQ-RUN-0376](../REQ-RUN-0376/requirements.md) - `examples/spike` stays outside the workspace.
- [REQ-RUN-0377](../REQ-RUN-0377/requirements.md) - no core crate depends on `sc-cron`.

---
