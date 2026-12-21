# `sc-runtime` Requirements

**ID Range:** REQ-RT-0001 through REQ-RT-0014; NFR-RT-0001 through NFR-RT-0004  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-09-19  
**Owner:** sc-runtime maintainers  

---

Crate-level requirements for `sc-runtime`. Repo-level requirements are in
[`../requirements.md`](../requirements.md); this crate's architecture and ADRs
are in [`architecture.md`](architecture.md). Extracted from
[`../sc-runtime-design.md`](../sc-runtime-design.md). Entries follow the
shared SC requirement template: each item has the three sections
`Requirement Statement`, `Rationale` and `Success Criteria`, in that order.
Every id is binding and is never reused.

## Purpose

`sc-runtime` is the assembled daemon: a bootstrap that builds the parts and
hands them to the project. It is the single assembly point, reduced to
assembly only. It is a dependency of the daemon binary and of tests, never
of the CLI.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-RT-0001 through REQ-RT-0014 | Requirements | - |
| NFR-RT-0001 through NFR-RT-0004 | Non-functional requirements | - |

---

## NFR-RT-0001: `sc-runtime` is assembly only, no registry, macro or wrapper

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

`sc-runtime` is a bootstrap, not a framework layer. The project passes in an
ordinary `utoipa_axum::OpenApiRouter` and an ordinary rmcp service, and they
are mounted as given, except that `.mcp(...)` sets the service's cancellation
token ([REQ-RT-0010](requirements.md)) and, when `DaemonConfig.allowed_hosts`
is non-empty, turns off its allowed-hosts check
([REQ-RT-0012](requirements.md)).

The public-surface table follows. The names are pinned. `Daemon::builder`
takes `&sc_transport::AppName`. This crate does not define or re-export
`sc_runtime::AppName`. The `testing` module and `DaemonFixture` sit behind the
non-default `test-util` feature. `#[doc(hidden)]` typestate markers
`NeedStores`, `NeedRoutes`, and `Ready` appear in the builder signature and are
not facade items.

| Kind of public item | How many | Name |
|---|---|---|
| Entry type whose only public function is the constructor that returns the builder | one | `Daemon` (`Daemon::builder`) |
| Builder type with exactly eight public methods: three project closure setters, one optional all-phase logger setter, one all-phase shutdown-token setter, and three alternative ready-state terminal run methods | one | `DaemonBuilder` (`stores`, `routes`, `mcp`, `logger`, `shutdown_on`, `run`, `run_with_cleanup`, `run_with_cleanup_and_bound`) |
| Configuration struct implementing `serde::Deserialize` | one | `DaemonConfig` |
| Error struct with private fields | one | `RuntimeError` |
| Error-kind enum | one | `RuntimeErrorKind` |
| Public module for tests, containing the fixture, behind `test-util` | one | `testing` (`testing::DaemonFixture`) |
| Read-only original MCP request body accessor | one | `mcp_request_body(&axum::http::request::Parts) -> Option<&[u8]>` |

Because the table is closed, the crate has no public trait, no public free
function beyond `mcp_request_body`, no public macro, and no `pub use` of an
item from another crate.

A macro definition is a procedural or declarative macro; the crate neither
defines nor exports one. A server-stack type is a type from `axum`, `rmcp` or
`sqlx`.

The generated `daemon` and `service` crates take `sc-command` directly as
fixed by [REQ-RUN-0301](../requirements.md). `sc-runtime` does not re-export
it, so the closed public-surface table remains complete.

**MUST statements:**

- The public items of sc-runtime MUST be exactly the items listed in the public-surface table.

**MUST NOT statements:**

- sc-runtime MUST NOT contain a command or operation registry.
- sc-runtime MUST NOT contain a macro definition.
- sc-runtime MUST NOT define a public type that wraps a server-stack type.

### Rationale

The repo-level decision [ADR-RUN-0001](../architecture.md) is that the
framework instantiates parts and the project wires them: operations are
ordinary async service functions, and REST, MCP and CLI are produced by the
standard derives of axum, rmcp and clap. A registry, macro or wrapper type in
this crate would put the framework back between the project and those
libraries, and would be code every project has to learn.

### Success Criteria

1. `crates/sc-runtime/Cargo.toml` has no `proc-macro = true` and the crate
   source contains no `macro_rules!` exported with `#[macro_export]`.
2. The `[public] facade` list of `boundaries/sc-runtime/sc-runtime.toml` is
   `Daemon, DaemonBuilder, DaemonConfig, RuntimeError, RuntimeErrorKind, mcp_request_body, testing`. It does not
   list `AppName`. It contains exactly one entry type, one builder type, one
   configuration struct, one error struct, one error-kind enum, the one read-only
   raw-body accessor and one test module, and nothing else. `IoCause` remains
   internal to the private error module and is not a facade item.
   `just lint` (which runs `sc-lint lint sc-boundary`) is clean. A default
   build does not expose `testing`. With `test-util`, the module exposes
   only `DaemonFixture`.
3. Inspection of the crate's rustdoc index (`cargo doc -p sc-runtime
   --no-deps`, and again with `--features test-util`): the builder type has
   exactly eight public methods (`stores`, `routes`, `mcp`, `logger`,
   `shutdown_on`, `run`, `run_with_cleanup`, `run_with_cleanup_and_bound`), the entry
   type has exactly one public function (`builder`), and the index does not
   list `sc_runtime::AppName`. `testing` appears only when `test-util` is on
   and exposes only `DaemonFixture`.
   The terminal run methods exist only in Ready; logger remains same-phase.
   Cleanup and bound receipt reuse the fixed runner; no additional public
   setter, registry, macro, wrapper, typestate or callback mechanism is allowed.
4. The `arch-qa` architecture review confirms no public type has a field or
   newtype payload of an `axum`, `rmcp` or `sqlx` type, and no registry
   structure exists.

---

