# sc-runtime Architecture

**ID Range:** ADR-RUN-0001 through ADR-RUN-0402  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Repo-level architecture and ADRs for `sc-runtime`, extracted from
[`sc-runtime-design.md`](sc-runtime-design.md). Requirements are in
[`requirements.md`](requirements.md). Crate-level architecture and ADRs live in
`docs/<crate>/architecture.md`:
[sc-config](sc-config/architecture.md),
[sc-transport](sc-transport/architecture.md),
[sc-command](sc-command/architecture.md),
[sc-runtime](sc-runtime/architecture.md).

ADR entries follow the shared SC requirement and ADR templates.

Decided in this document: ADRs live in the architecture files; the design's
`docs/adr/` directory is not used; the design's gate "ADR amendments written
and accepted" is met by ADR-RUN-0001 and ADR-RUN-0201 being Active.

An ADR whose status field reads Active or Approved is binding on every plan,
change and fix. An ADR whose status field reads Proposed is not binding, and
no sprint may depend on it, until it is made Active. ADR ids have the form
`ADR-<DOMAIN>-nnnn`, where the domain is `RUN` (this file), `CFG`, `TRN`,
`CMD`, `RT` or `CRNC` (the crate files).

## System shape

**Product framing:** sc-runtime is a **published scaffolding framework** for
many independent consumer projects (agent-first JSON CLI, mandatory actionable
errors, MCP on the same router, SQLite locally with a path to additional sqlx
store backends). See [`framework-charter.md`](framework-charter.md).

`sc-runtime` produces two kinds of thing: reusable library crates and a
template that is rendered once into a project and then belongs to that
project. The public release artifacts are `sc-config`, `sc-transport`,
`sc-command`, `sc-runtime`, optional `sc-cron` and optional `sc-cron-commands`
(removed in phase-h, ADR-RUN-0025), each independently versioned, and from release 0.5.0 the storage
crates `sc-storage`, `sc-runtime-db-sqlx` and `sc-runtime-db-sqlite` (ADR-RUN-0023;
phase-m D73); the workspace also holds
`sc-config-py`, which ships only as the sc-config wheel (ADR-CFGPY-0001). Under the 2026-10-30 timing amendment
in [REQ-RUN-0702](requirements.md), b-18 owns real development composition,
JSONL/lifecycle proof, qualified exact-kit installation, and pre-publication
source contracts. Actual publication, registry-only generated proof, and the
same-source `v0.1.1` tag are gated release work in `run-h0h` after Phase B.
The 2026-10-31 [ADR-RUN-0017](#adr-run-0017-initial-release-observability-shim)
authorizes a planned initial release with the real registry 1.5.0 pair,
command-owned contract and private generated adapter. Capability-proven 1.5.1
cleanup is separate future work. Development package/path removal, exact
registry identity, verified package/admission proof and human authorization
remain release predicates; the source change is under verification.

| Layer | What it holds | Owner | Lives in |
|---|---|---|---|
| Standalone crates | config loading; listener and client connector; response envelope | this repo, public release artifacts | `crates/sc-config`, `crates/sc-transport`, `crates/sc-command` |
| Assembly crate | singleton lock, router merge, serve, graceful shutdown, test fixture | this repo, public release artifact | `crates/sc-runtime` |
| Optional reusable scheduler | Rust/Python/Monty cron hooks stored through `Storage<CronRow>` | this repo, public release artifact | `crates/sc-cron` |
| Optional cron command adapter | versioned cron command DTOs and an injectable executor; uses sc-cron only under the `scheduler` feature | this repo, public release artifact; removed in phase-h (ADR-RUN-0025) | `crates/sc-cron-commands` |
| Python binding | thin binding of sc-config, shipped only as the sc-config wheel; no dependents | this repo, `publish = false` (ADR-CFGPY-0001) | `crates/sc-config-py` |
| SQLite storage adapter | the SQLite adapter of `sc-storage`: one writer thread and a reader pool (ADR-RUN-0023) | this repo, published from release 0.5.0 (phase-m D73) | `crates/sc-runtime-db-sqlite` |
| Application layer | operations, routes, MCP tools, CLI commands, stores, schemas | the generated project | rendered from `template/` |
| Generation tooling | options contract, fixtures, driver, wizard | this repo, not published | `wizard/`, `scripts/`, `tests/unit/` |

The scheduler sits above sc-command (the ADR-RUN-0017 edge) and sc-storage (PRD-CRON-2); it has no
edge to sc-config or sc-transport (ADR-RUN-0003). The cron command adapter sits
above the scheduler and sc-command, and the Python binding above sc-config.

The dividing rule is upgradeability: generated code cannot be upgraded after
birth, a dependency can. So anything that should improve across all projects is
in a crate, and anything a project will want to edit is in the template.

## Runtime architecture

One daemon process owns the stores, and every client reaches it over HTTP
through one Axum router. REST handlers and MCP tools are both thin: each
deserialises into an `api-types` struct and calls the same async service
function, which is the only code path to SQL.

```mermaid
flowchart LR
  CLI[clap CLI] -->|HTTP, UDS or TCP| R[axum Router]
  FE[frontend] -->|HTTP| R
  MC[MCP client] -->|Streamable HTTP| R
  R --> H[REST handlers]
  R --> M[rmcp tools at /mcp]
  H --> S[service fns]
  M --> S
  S --> A[(store-sqlite)]
  S --> B[(store-postgres, later)]
```

Request path for one operation: the CLI posts `CreateWidget` JSON to
`/ops/widget.create`; the handler calls `service::create_widget(stores,
input)`; the service function runs a checked sqlx query in the store crate; the
`Result<Widget, sc_error::Error>` becomes an envelope on the way out. An MCP
`tools/call` for `widget_create` joins the same path at the service function,
with the same `CreateWidget` struct as its input schema.

Daemon start-up, performed by `sc_runtime::Daemon::builder()` in a fixed order:
take the config the project already loaded; resolve the instance root and take
the `daemon.lock` singleton; call the project's stores closure; merge the
project's router with the OpenAPI document route, a health route and the MCP
service; bind the listener through `sc-transport` and serve until SIGINT or
SIGTERM. The project's `main.rs` loads config with `sc-config` and initialises
`sc-observability` itself before calling the builder.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)). There is one
`axum::Router`, served unchanged on the one listener `run()` binds. v0.1 binds
exactly one listener. `TransportConfig` is `#[non_exhaustive]` and has no
`additional_endpoints` field
([REQ-RT-0001](sc-runtime/requirements.md)).

## Crate graph

This section mirrors [REQ-RUN-0005](requirements.md), which owns the
workspace-internal edges and the forbidden edges.

| Crate | Workspace crates it depends on | Forbidden edges (`forbidden_edges`) |
|---|---|---|
| `sc-config` | none | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types`, `tokio` |
| `sc-config-py` | MUST: `sc-config` with its `yaml` and `toml` cargo features; extension module `sc-error-py` (D12). No workspace crate depends on `sc-config-py` | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-cron-commands` |
| `sc-transport` | none | `sc-config`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types` |
| `sc-command` | MUST: extension module `sc-error-http` (ANC-009, ANC-011) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp` |
| `sc-runtime` | MUST: `sc-transport` with its `server` cargo feature, `sc-command` with its `server` cargo feature, and `sc-observability-types` for injected canonical events. The edge `sc-runtime` -> `sc-config` is absent | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sqlx` (cargo tree; not a workspace member), `sc-observability`, `sc-observability-otlp` |
| `sc-storage` | none ([ADR-RUN-0023](architecture.md)) | every workspace crate, `rusqlite`, `sqlx` |
| `sc-runtime-db-sqlite` | MUST: `sc-storage` ([ADR-RUN-0023](architecture.md)) | `sc-runtime-db-sqlx`, `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`. `sqlx` is absent and is checked with `cargo tree`, because it is not a workspace member |
| `sc-runtime-db-sqlx` | MUST: `sc-storage` ([ADR-RUN-0023](architecture.md)) | `sc-runtime-db-sqlite`, `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`. The `sqlx` SQLite driver is absent and is checked with `cargo tree` |
| `sc-cron` | MUST: `sc-invoke` ([ADR-RUN-0025](architecture.md)); registry `sc-observability-types`; `sc-storage` with its `async` cargo feature for the schedule store (PRD-CRON-2); TEMPORARY `sc-command` at the shared workspace version, defaults off/no features, for the contract (ADR-RUN-0017) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite` as a normal dependency (dev-dependencies for tests are permitted, [REQ-CRON-0101](sc-cron/requirements.md)), `sc-observability`, `sc-observability-otlp`. `sqlx` is absent and is checked with `cargo tree` |
| `sc-invoke` | none; its dependencies are crates.io only (`async-trait`, `process-wrap`, `sc-error`, `serde`, `serde_json`, `tokio`, `tokio-util`). Allowed dependents: `sc-cron`, `monty-invoke` | none declared (`forbidden_edges = []` in `boundaries/sc-invoke/sc-invoke.toml`) |
| `monty-invoke` | MUST: `sc-invoke` ([ADR-RUN-0025](architecture.md)) | none declared (`forbidden_edges = []` in `boundaries/monty-invoke/monty-invoke.toml`) |
| `sc-script` | MUST: `sc-command` and `monty-invoke`; extension module `sc-error-py` (D12); optional `pyo3` ([ADR-RUN-0034](architecture.md)) | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-runtime`, `sc-cron`, `sc-storage`, `sc-observability-types`, `sc-invoke`, `sc-config`, `sc-transport`. Python runs embedded through the optional `pyo3` dependency (ADR-RUN-0034, amended 2026-12-24 by the owner, embedded Python). `sc-storage` and `sc-observability-types` removed 2026-12-24 by architect ruling (pyr): a script gets a plain connection and the app's own objects, so sc-script needs neither |
| `sc-runtime-desktop` | MUST: `sc-transport` and `sc-command` with default features; crates.io `tauri` 2. Allowed normal dependent: the generated `desktop` crate only; the generated `daemon` crate takes it as a dev-dependency (ADR-RUN-0303 point 9) | `sc-runtime` as a normal dependency (a dev-dependency for its tests is permitted) |

The extension modules `sc-error-http`, `sc-error-cli` and `sc-error-py` are
not workspace members (D7, ANC-011): each is a self-contained crate folder
with its own workspace, so it has no row and no boundary manifest, and an edge
to one appears only in the depending crate's cell.

`sc-observability-types` is allowed on `sc-command`, `sc-runtime` and
`sc-cron`; command temporarily owns the contract and runtime/cron construct canonical events from the published values.
The table lists the full forbidden-edge policy. Manifest `forbidden_edges`
list only targets that are workspace members in that crate's lint tree;
crates.io names and other non-member targets are enforced by criterion 2 of
[REQ-RUN-0005](requirements.md) (`cargo tree`). sc-lint 0.8.0 cannot fail a
crates.io edge, so direct-depth cargo-tree checks prove `sc-runtime` and
`sc-cron` link the types crate but not the full logging runtime.
`allowed_dependents` is empty for `sc-config-py`, `sc-runtime`,
`sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron` and `sc-script`; it is `sc-script` for `monty-invoke`; it is `sc-cron` and `monty-invoke` for `sc-invoke`, and `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-cron` for `sc-storage` (amended 2026-12-07, phase-h; `sc-script` added 2026-12-23, phase-l, and removed 2026-12-24, ADR-RUN-0034); it is `sc-config-py` only for
`sc-config` ([ADR-CFG-0003](sc-config/architecture.md) decision 6), `sc-runtime` and
`sc-runtime-desktop` for `sc-transport`, and `sc-runtime-desktop` plus, temporarily
under ADR-RUN-0017, `sc-runtime` and `sc-cron`, plus `sc-script`, for `sc-command`. The
edge `sc-runtime` -> `sc-config` is absent. It is not an `allowed_dependents`
entry. `boundaries/sc-runtime/sc-runtime.toml` lists it under `forbidden_edges`.
`sc-runtime` does not depend on `sc-config` and does not load configuration
([NFR-RT-0002](sc-runtime/requirements.md)).

The allowed third-party dependencies of each crate are owned by that crate's
NFR and are not restated here:
[NFR-CFG-0002](sc-config/requirements.md) for `sc-config`,
[NFR-TRN-0001](sc-transport/requirements.md) for `sc-transport`,
[NFR-CMD-0001](sc-command/requirements.md) for `sc-command`,
[NFR-RT-0003](sc-runtime/requirements.md) for `sc-runtime`.

There is no edge among `sc-config`, `sc-transport` and `sc-command`.
`sc-runtime` assembles transport/command; cron temporarily knows only the
command contract, under ADR-RUN-0017. The inter-crate edges
and each crate's public facade list are recorded in
`boundaries/<crate>/*.toml` and enforced by `sc-lint-boundary`.
Feature-conditional dependencies (`axum` and `rmcp` only behind `server`) are
enforced by `cargo tree` checks, because the manifest format has no
cargo-feature key ([ADR-RUN-0003](architecture.md)). The crate graph of a
generated project is [ADR-RUN-0303](architecture.md).

## Generation architecture

One answers JSON file drives generation. It comes from the Wyvern wizard, from
a wizard prefilled by an agent, or directly from `--var-file`. The driver
validates it against `wizard/answers.schema.json`, writes a `[values]` TOML
file, runs `cargo generate` on `template/`, runs `sc-compose` on the two
agent-facing Jinja documents, then runs `just lint` and `just test` in the new
project. Template CI runs the same driver over every fixture in
`wizard/fixtures/`.

## Index of ADRs

- [ADR-RUN-0017: Initial release observability shim](#adr-run-0017-initial-release-observability-shim) (2026-10-31 amendment).

`Active` is binding. `Proposed` is not binding. Sprint a-1 made
ADR-RUN-0203 and ADR-RUN-0402 `Active`.

| Id | Title | Status |
|---|---|---|
| ADR-RUN-0001 | Framework instantiates, project wires; no command registry | Active |
| ADR-RUN-0028 | `Daemon::builder()` is the single assembly point | Active |
| ADR-RUN-0002 | Thin template; crates published and named by version | Active |
| ADR-RUN-0031 | Template in the same repository; generated manifests name crates by version | Active |
| ADR-RUN-0032 | Placement rule for new code: crate or template | Active |
| ADR-RUN-0033 | Release workflows are sc-publish kit output | Active |
| ADR-RUN-0003 | Crate dependency graph and the `server` cargo feature | Active |
| ADR-RUN-0004 | `sc-observability` is initialised by the project, not wrapped | Active |
| ADR-RUN-0005 | Lint and `just` infrastructure belong to sc-lint | Active |
| ADR-RUN-0029 | This repository's own crates are linted by the standard sc-lint setup | Active |
| ADR-RUN-0006 | Library errors are typed values; no public panics | Active |
| ADR-RUN-0007 | Async end to end on Tokio; `sc-config` is synchronous | Active |
| ADR-RUN-0008 | Requirements must mean less code; prefer standard designs | Active |
| ADR-RUN-0009 | Daemon-process tests run in a virtual machine; no test daemon | Active |
| ADR-RUN-0010 | Two AppName newtypes; no runtime name | Active |
| ADR-RUN-0011 | No sleep or `block_on` on the hot path; no `Mutex` guard across `.await` | Active |
| ADR-RUN-0012 | Rusqlite writer is its own crate; template store-sqlite uses it | Active |
| ADR-RUN-0015 | Benchmark campaigns in a controlled environment | Active |
| ADR-RUN-0201 | Daemon owns the database; all clients use HTTP | Active |
| ADR-RUN-0202 | One Axum router carries REST, OpenAPI and MCP | Active |
| ADR-RUN-0030 | rmcp is pinned to a minor version, and `mcpkit-axum` and `aide` are not used | Active |
| ADR-RUN-0203 | Library versions on one router; one struct for both schemas | Active |
| ADR-RUN-0204 | The CLI auto-starts the daemon, launched as launchd would | Deferred — post-core application layer |
| ADR-RUN-0301 | One store crate per database backend | Active |
| ADR-RUN-0302 | One shared `api-types` struct; no generated Rust client | Active |
| ADR-RUN-0303 | Crate graph of the generated workspace | Active |
| ADR-RUN-0304 | CLI commands are two pure functions, tested without a daemon | Deferred — architecture reopened |
| ADR-RUN-0305 | SQLite and Postgres meet in a generated consumer adaptor | Active |
| ADR-RUN-0306 | General database commands ship on CLI, MCP, and HTTP | Active |
| ADR-RUN-0307 | write_rows upserts one row identity | Active |
| ADR-RUN-0401 | Generation pipeline and the `answers.schema.json` contract | Active |
| ADR-RUN-0402 | `cargo-generate` mechanics used by the generation pipeline | Active |

---

## ADR-RUN-0017: Initial release observability shim

**Status:** Active  
**Version:** 0.1.0  
**Decision Date:** 2026-10-31

### Context

Release amendment; its source is under verification. Amends: ADR-RUN-0003/0004/0006/0007; ADR-CMD-0001/0002/0003;
ADR-RT-0001; REQ-RUN-0005/0309/0503/0701/0702; REQ-CMD-0002;
REQ-CRON-0001; REQ-RT-0001; NFR-RUN-0002/0009, NFR-CMD-0001/0002/0003
and NFR-RT-0002/0003, only as specified below.

### Decision

The initial five-package `0.1.1` release may use actual registry observability
1.5.0 without waiting for unpublished 1.5.1. One temporary
`sc_command::observability` module owns `CanonicalLog`, `SharedCanonicalLog`,
`NoopCanonicalLog` and non-default std-only `test-util` doubles. Command remains
a leaf and gains no external dependency. It temporarily pins its existing
types dependency to `=1.5.0`; root/runtime/cron caret 1.5.0 requirements unify
with it. This exact-pin exception bounds the inspected validator and type
identity but prevents resolution with consumer requirements for newer types.

Permit only cron's normal `sc-command` edge, at the shared workspace
version, with defaults disabled and no features. Command allowed_dependents becomes exactly runtime+cron. Runtime
uses its existing server-enabled command edge. Restore the original cron
forbidden edge and runtime-only command dependent at cleanup. All other
workspace boundaries, all five SDK normal/build/transitive full-runtime/OTLP
exclusions, and absolute sc-compose/ATM package/import exclusions remain.
The neutral event receiver is the sole exception to command's handler-trait
ban; no REST/MCP handler, extractor, router, macro or framework abstraction is
added. Canonical values/errors remain the actual published types identity.

Generated application source owns a private inline `LoggerAdapter` around one
real `Arc<v2::Logger>`; generated logger/types are pinned to `=1.5.0`. This
small composition-only orphan-rule bridge is justified against ADR-RUN-0002's
placement rule: it wires a concrete application-owned logger to an SDK port,
contains no reusable service behavior, and needs no sixth published crate.
It forwards service identity and `try_log`, preserving native EventErrors,
shared handle identity, best-effort outcomes and existing lifecycle precedence.

Two explicit panic-policy changes apply. Preserve the existing infallible
Noop fallback with an invariant exception **only** for the fixed `"noop"`
ServiceName literal validated against exact types 1.5.0, never caller or
environment data. Generated adapter code catches unwind around **only** real
`try_log`, returning fixed value-free `EventError::Routing` code
`DAEMON.OBSERVABILITY_ADMISSION_PANIC`, cause `Logging admission panicked.`
and recovery `Restart the daemon to restore logging; the application operation
is unaffected.` No panic/event/provider payload or recursive log is included.
This does not repair poison, catch abort, suppress an application panic hook,
or protect arbitrary callbacks. `try_log` takes internal locks; prompt queue
admission is not wait-free. `CanonicalLog::emit` retains the foreign canonical
EventError signature as an explicit exception to command-owned error rules.

Delete the unpublished development facade/adapter and path/rewrite plumbing
during implementation. Replace release guards with exact bridge-profile,
all-five normal/build identity and capability checks; do not disable them.
Single multi-package verified dry run precedes publication. Actual clean
registry-generated proof follows all five publications and uses the same source
commit as the `v0.1.1` tag. Authorization, credentials, release preflight,
qualified kit/inventory and controlled-host benchmarks remain required.

### Rationale

Owner request and explicit sc-observability correction quoted in the
[release amendment](plans/phase-b/initial-release-observability-shim.md#scope-and-owner-direction).

### Consequences

Track upstream cleanup separately from the initial release epic. Refresh actual
registry availability at each readiness run, independently of the old lock;
indeterminate discovery fails release closed. A published matching 1.5.1 pair
must pass an isolated registry signature/direct `Arc<Logger>` to upstream
SharedCanonicalLog probe. Published incompatibility blocks release for
remediation; working capability makes shim mode fail until cleanup removes the
local trait, inline adapter, exact pins and cron-command edge and restores the
original boundary. A version number alone never proves capability.

The local and upstream traits are nominally different. Retain a command source
path re-export only if representative current-consumer/custom-impl and new
upstream probes prove the supported selection and an explicit version strategy
requires it. No old/new SDK identity promise follows from a re-export. Choose
a coordinated breaking SDK minor if compatibility requires it; no permanent
adapter, second contract or cron edge may remain. The bounded owned paths,
commands and proof order are in the [implementation plan](plans/phase-b/initial-release-observability-shim.md).
This documentation amendment claims no implementation, QA or publication pass.

---

## ADR-RUN-0001: Framework instantiates, project wires; no command registry

**Status:** Active  
**Version:** 1.4.0
**Decision Date:** 2026-09-19  

### Context

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003): a service function returns `sc_error::Error` in place of `OpError`.

Source: sc-runtime design, 2026-09-19: the principle was stated by the owner;
replacing the command registry with shared service functions is a design
recommendation accepted for sprint planning. This ADR amends SC scaffold
ADR-013 (single assembly point / command registry). The single assembly point
is recorded in [ADR-RUN-0028](architecture.md).

`sc-runtime` is a `cargo-generate` template plus the published library crates
of the workspace (the member table of [REQ-RUN-0001](staging/REQ-RUN-0001/requirements.md))
that together give a new project a working daemon: an Axum HTTP server, an MCP server (the `rmcp`
crate), a clap CLI and sqlx stores. Every operation of such a project must be
reachable from three surfaces: a REST route, an MCP tool and a CLI command.

An earlier plan for this scaffold used a typed command registry. A project
would register each command once, and the framework would generate the REST,
MCP and CLI adapters from the registry. That plan also called for a single
assembly point where the daemon is put together. That plan is the decision
this ADR amends: the single assembly point is kept, the command registry is
not.

A registry puts the framework between the project and Axum, rmcp and clap.
That requires wrapper types around those libraries, a macro or code generator
that this repository must maintain, and a framework opinion about what a
command is. A project could then do only what the wrappers expose.

### Decision

1. An operation MUST be defined in project code as two request/response
   structs in the generated project's `api-types` crate plus one `async fn` in
   its `service` crate, of the form
   `pub async fn create_widget(s: &Stores, input: CreateWidget) -> Result<Widget, sc_error::Error>`.
2. The REST handler (`daemon/src/routes.rs`, `#[utoipa::path]` plus an axum
   handler), the MCP tool (`daemon/src/mcp.rs`, rmcp `#[tool]`) and the CLI
   command (`cli` crate, clap derive) MUST each be written with that library's
   own derive or macro. Each MUST only deserialise into the `api-types` struct
   and call the service function (the CLI reaches it over HTTP).
3. Moved to [ADR-RUN-0028](architecture.md): the single assembly point.
4. The workspace library crates MUST NOT contain a command registry, a proc-macro,
   a code generator, or a public type that wraps or re-exports an Axum, rmcp or
   sqlx type. Excepted: `sc-command`'s `Ops::add`, `Ops::add_with_access`, `Built`,
   `Surfaces` and the public enum `AccessMode`, the bounded exception that [ADR-CMD-0002](sc-command/architecture.md) names.
   They keep no operation registry beyond that exception's name-uniqueness set,
   and `Built` hands back utoipa-axum's `OpenApiRouter` and rmcp's `ToolRouter`
   unwrapped. Also excepted: `sc-record-attr`, the one proc-macro crate, a
   no-op stand-in for the `sc_lint` record attribute
   ([REQ-RUN-0001](staging/REQ-RUN-0001/requirements.md) member table;
   decision run-phase-j.275).

   Proposed amendment (phase-n D14), pending owner ratification: the bounded Doctor exception is also excepted: `sc-command`'s `Doctor` check trait, its finding type, one registry of checks and one `doctor` operation added through `Ops::add`. Named registries of checks, env sources and backends are not operation registries.
5. Moved to [ADR-RUN-0028](architecture.md).
6. Moved to [ADR-RUN-0028](architecture.md).

### Rationale

Amended 2026-12-24 in phase-l (architect ruling pyr, plan task run-phase-l.66): point 4's bounded exception also covers `Ops::add_with_access` and the public enum `AccessMode`, which ADR-CMD-0002 admits for script endpoint access modes; neither wraps an Axum, rmcp or sqlx type.

Each library keeps its own derive or macro, so a project can do anything Axum,
rmcp or clap can do, and this repository maintains no wrapper types, macro or
code generator.

### Consequences

Which routes exist, which store a route uses and what data moves between
stores are project decisions in ordinary Rust. Anything Axum, rmcp or clap can
do, a project can do, using those libraries' own documentation.

The cost: nothing in these crates keeps the REST, MCP and CLI views of an
operation in step. Detecting drift between the three surfaces is left to the
sc-lint project and is not built in this repository
([ADR-RUN-0005](architecture.md)).

### Alternatives Considered

- A typed command registry with generated REST, MCP and CLI adapters.
  Rejected because it needs wrapper types and a generator maintained here, and
  limits projects to what the wrappers expose.
- A macro system that expands one annotated function into the three surfaces.
  Rejected for the same reason: it is a proc-macro crate this repository would
  own, where `#[utoipa::path]`, `#[tool]` and clap derive already exist.
- A portable abstraction (a trait) over the three surfaces. Rejected because
  it gives the framework an opinion about what an operation is and hides the
  libraries' real APIs from the project.

### Implementation

Enforced by: `arch-qa` review of each change against the points above and [ADR-RUN-0028](architecture.md).
That review is the mechanism for point 4's ban on public types that wrap or
re-export an Axum, rmcp or sqlx type, because `sc-lint-boundary` has no
wrapper-type analysis; [NFR-RUN-0003](requirements.md) (the repository contains no command
registry, macro system, code generator, portable query layer or wrapper type),
with its `proc-macro` and `macro_rules!` greps; the `[public] facade` list in
the `sc-runtime` boundary manifest under `boundaries/sc-runtime/`, checked by
`sc-lint-boundary` through `just lint`, which makes every addition to the
crate's exported items a visible manifest change for that review.
`sc-lint-boundary` checks inter-crate edges and the public facade list only.

### Related Documents

- [NFR-RUN-0003](requirements.md): standard crates used the documented way; no registry,
  macro system, generator or wrapper type.
- [REQ-RUN-0201](requirements.md): one operation reaches SQL from REST, MCP and the CLI only
  through one service function.
- [ADR-RUN-0028](architecture.md): the single assembly point, split from this ADR (points 3, 5 and 6).
- [REQ-RT-0001](sc-runtime/requirements.md): the builder and its fixed step order.
- [REQ-RT-0003](sc-runtime/requirements.md): `Stores` is an opaque generic parameter.
- [REQ-TRN-0002](sc-transport/requirements.md): how `sc-transport` resolves the instance
  root.

---

## ADR-RUN-0028: `Daemon::builder()` is the single assembly point

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  
**Decision Date:** 2026-09-19  

### Context

Split from [ADR-RUN-0001](architecture.md) points 3, 5 and 6 (sc-runtime
design, 2026-09-19), which amend SC scaffold ADR-013.

A new project's daemon must be put together from the config the project
loaded, the `<instance-root>/daemon.lock` singleton, the project's stores, its
routes and MCP service, and a listener. The earlier scaffold plan called for a
single assembly point where the daemon is put together, and also for a typed
command registry; ADR-RUN-0001 keeps the single assembly point and drops the
registry. The problem is where and how that assembly happens when the
framework must not stand between the project and Axum or rmcp: no wrapper
types, and no framework opinion about the project's stores.

### Decision

1. `sc_runtime::Daemon::builder()` in `crates/sc-runtime` is the single
   assembly point. It MUST do assembly only, in this order: take the config the
   project already loaded; resolve the instance root and take the
   `<instance-root>/daemon.lock` singleton; call the project's stores closure;
   merge the project's router, the OpenAPI document route, a health route and
   the MCP service if one was given; bind the listener through `sc-transport`
   and serve with graceful shutdown on SIGINT and SIGTERM.
2. The project MUST pass the builder an ordinary `utoipa_axum::OpenApiRouter`
   and, optionally, an ordinary rmcp service, each returned from a closure.
3. `Stores` is a plain struct defined by the project. `sc-runtime` MUST NOT
   inspect it; it MUST only hand the value returned by the stores closure to
   the project's routes closure and MCP closure.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)).

The builder's signature and methods are recorded in
[ADR-RT-0001](sc-runtime/staging/ADR-RT-0001/architecture.md) and
[ADR-RT-0005](sc-runtime/staging/ADR-RT-0005/architecture.md). v0.1 binds exactly one
listener. `TransportConfig` is `#[non_exhaustive]` and has no
`additional_endpoints` field ([REQ-RT-0001](sc-runtime/requirements.md)).
There is one `axum::Router`, served on that listener.

### Rationale

One place assembles the daemon in a fixed order, and the project hands it
ordinary Axum and rmcp values, so the framework adds no wrapper around those
libraries and never looks inside the project's `Stores`.

### Consequences

Positive: the project's router, MCP service and `Stores` stay ordinary Rust
values that the project builds with each library's own API, and every daemon
starts in the same order.

Negative: the project cannot change the assembly order, and v0.1 serves one
`axum::Router` on exactly one listener.

### Alternatives Considered

- A typed command registry from which the framework generates the REST, MCP
  and CLI adapters and assembles the daemon. Rejected in
  [ADR-RUN-0001](architecture.md) because it needs wrapper types and a
  generator maintained here, and limits projects to what the wrappers expose.

### Related Documents

- [ADR-RUN-0001](architecture.md): operations, the three surfaces and no command registry; this ADR was split from it.
- [REQ-RT-0001](sc-runtime/requirements.md): the builder and its fixed step order.
- [REQ-RT-0003](sc-runtime/requirements.md): `Stores` is an opaque generic parameter.
- [REQ-TRN-0002](sc-transport/requirements.md): instance root resolution.

---

## ADR-RUN-0002: Thin template; crates published and named by version

**Status:** Active  
**Version:** 1.1.0  
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19: independent crates stated by the owner; one repository with crates.io versions is a design recommendation accepted for sprint planning. Replaces an earlier scaffold plan of path dependencies extracted later. Amended 2026-10-24 (sprint a-7). Split on 2026-12-20 (decision run-phase-j.275, at most four MUST statements per record): points 3-5 moved to [ADR-RUN-0031](#adr-run-0031-template-in-the-same-repository-generated-manifests-name-crates-by-version), point 6 to [ADR-RUN-0032](#adr-run-0032-placement-rule-for-new-code-crate-or-template), points 7-9 to [ADR-RUN-0033](#adr-run-0033-release-workflows-are-sc-publish-kit-output).

`sc-runtime` delivers reusable code to projects in two ways: as a
`cargo-generate` template rendered once into a new project, and as library
crates the project depends on. Code rendered from a template belongs to the
project from that moment and cannot be upgraded from here. A dependency can be
upgraded with `cargo update`.

An earlier plan for this scaffold started the reusable crates as path
dependencies whose source was copied into each generated project, to be
extracted into published crates in a later phase. Copied source has no upgrade
path: every fix would have to be re-applied by hand in every project.

### Decision

1. `sc-config`, `sc-transport`, `sc-command` and `sc-runtime` MUST be separate
   crates under `crates/` from the first commit, each a member of the root
   Cargo workspace of the repository `randlee/sc-runtime`.
2. Each crate MUST be published separately to crates.io with its own version,
   README and tests, and MUST be usable without the template.
3. Moved to [ADR-RUN-0031](#adr-run-0031-template-in-the-same-repository-generated-manifests-name-crates-by-version).
4. Moved to [ADR-RUN-0031](#adr-run-0031-template-in-the-same-repository-generated-manifests-name-crates-by-version).
5. Moved to [ADR-RUN-0031](#adr-run-0031-template-in-the-same-repository-generated-manifests-name-crates-by-version).
6. Moved to [ADR-RUN-0032](#adr-run-0032-placement-rule-for-new-code-crate-or-template).
7. Moved to [ADR-RUN-0033](#adr-run-0033-release-workflows-are-sc-publish-kit-output).
8. Moved to [ADR-RUN-0033](#adr-run-0033-release-workflows-are-sc-publish-kit-output).
9. Moved to [ADR-RUN-0033](#adr-run-0033-release-workflows-are-sc-publish-kit-output).

### Rationale

Published crates can be upgraded with `cargo update`, while code copied into a
project cannot; separate crates are usable by programs that are not
sc-runtime daemons.

### Consequences

Positive: generated projects pick up fixes with `cargo update`, and any crate
can move to its own repository later without an API change.

Negative: publishing becomes part of every release, and each crate's public
API is a semver contract from `v0.1.0`.

### Alternatives Considered

- Path dependencies copied into each generated project, extracted later.
  Rejected because copied code can never be upgraded.
- One monolithic `sc-runtime` crate. Rejected because config loading, the
  transport and the response envelope are useful to programs that are not
  sc-runtime daemons, and a CLI would have to link the daemon's dependencies.

### Implementation

Enforced by: `req-qa` on [REQ-RUN-0001](requirements.md) (point 1: the member-table crates
under `crates/` in one workspace); `req-qa` on
[REQ-RUN-0002](requirements.md) (point 2: each crate builds, tests and publishes on its
own).

### Related Documents

- [REQ-RUN-0001](requirements.md): one repository, one workspace, the member-table crates.
- [REQ-RUN-0002](requirements.md): each crate builds, tests and publishes on its own.
- [ADR-RUN-0031](#adr-run-0031-template-in-the-same-repository-generated-manifests-name-crates-by-version), [ADR-RUN-0032](#adr-run-0032-placement-rule-for-new-code-crate-or-template), [ADR-RUN-0033](#adr-run-0033-release-workflows-are-sc-publish-kit-output): former points 3-9.

---

## ADR-RUN-0031: Template in the same repository; generated manifests name crates by version

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19 (one repository with crates.io versions, a design recommendation accepted for sprint planning). Split from [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version) points 3-5 on 2026-12-20; the point numbers are kept.

The problem is where the template lives relative to the crates, and how a
generated project names the crates. The template and the crates change
together: a crate API change is followed by a template change. Template CI must be able to test the template against the
crates. A generated project must still depend on the crates in a way that can
be upgraded, and the template's files are `cargo-generate` sources with
placeholders, not compilable Rust until rendered.

### Decision

3. `template/` MUST live in the same repository as the crates, so that
   template CI can test the template against the crates at the same commit.
   `template/` MUST NOT be a member of the root Cargo workspace, because its
   files are `cargo-generate` template sources that contain placeholders and
   are not a compilable package until rendered.
4. Every `Cargo.toml` rendered into a generated project MUST name these crates
   by crates.io version requirement and MUST NOT contain a `path =` dependency
   on any of them.
5. Before the first publish, and when testing unreleased changes, a
   `[patch.crates-io]` entry or a git tag MAY stand in for the published
   version.

### Rationale

One repository lets a crate change and its template change land and be tested
in one commit, and a crates.io version requirement keeps every generated
project upgradeable by `cargo update`.

### Consequences

Positive: template CI tests the template against the crates at the same
commit, and rendered manifests carry no checkout path.

Negative: Open: point 3's same-commit testing needs a generated project to resolve
the crates of the [REQ-RUN-0001](staging/REQ-RUN-0001/requirements.md) member table from the checked-out `crates/` directory and not from
crates.io. Who writes the `[patch.crates-io]` entry that does this (a template
option, the driver `scripts/new_project.py`, or the CI workflow) is undecided
([REQ-RUN-0003](requirements.md)). The release run of the fixture matrix
resolves the crates from crates.io ([REQ-RUN-0702](requirements.md)), so that
run tests the published versions and not the same commit.

### Alternatives Considered

- One repository per crate from day one. Rejected because a change that
  touches a crate and the template together could no longer be made and
  tested in one commit.
- Path dependencies copied into each generated project. Rejected because
  copied code can never be upgraded.

### Implementation

Enforced by: `req-qa` on [REQ-RUN-0001](requirements.md) (point 3: `template/`
outside the workspace); `req-qa` on [REQ-RUN-0003](requirements.md) (points 4 and 5:
rendered `Cargo.toml` files contain version requirements and no `path =` entry
for these crates); the fixture matrix ([REQ-RUN-0701](requirements.md)).

### Related Documents

- [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version): the crates; this record is its former points 3-5.
- [REQ-RUN-0003](requirements.md): generated projects name the crates by version, never by path.
- [REQ-RUN-0702](requirements.md): the release resolves the crates from crates.io.

---

## ADR-RUN-0032: Placement rule for new code: crate or template

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19; the review check in point 6 is decided in this document. Split from [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version) point 6 on 2026-12-20; the point number is kept.

Code rendered from the template belongs to the project and cannot be upgraded
from here, while code in a crate is upgraded with `cargo update`. New code has
to go to one of the two, and a template that grows freezes more code into
every project.

### Decision

6. Placement rule for new code: code that should improve across all projects
   MUST go in a crate; code a project will want to edit MUST go in the
   template. Check, decided in this document: a change that adds Rust code
   under `template/` other than the example operation, the wiring of routes,
   MCP tools, CLI commands and stores, or configuration MUST state in its
   sprint document why that code cannot live in a crate.

### Rationale

Code every project should keep improving stays upgradeable in a crate, and
the template holds only what a project will edit.

### Consequences

Positive: the template stays small, which keeps the fixture matrix (one
generated project per answers fixture) cheap to run.

Negative: a change that adds other Rust code under `template/` costs a written
justification in its sprint document and an `arch-qa` review.

### Alternatives Considered

- Copying reusable code into the template. Rejected because copied code can
  never be upgraded: every fix would have to be re-applied by hand in every
  project.

### Implementation

Enforced by: `arch-qa` review of the sprint document for point 6.

### Related Documents

- [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version): the crates; this record is its former point 6.

---

## ADR-RUN-0033: Release workflows are sc-publish kit output

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-10-24  

### Context

Source: sprint a-7 amendment of [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version), 2026-10-24: points 7-9, the publish and release contract. Split from ADR-RUN-0002 on 2026-12-20; the point numbers are kept.

The problem is who owns the release workflows and what a GitHub Release
carries. Every release publishes the crates in order, after version and
visibility checks and with publication authorization. The pinned sc-publish kit's
`install.py` writes the release workflows and scripts that do this. A release
workflow written or edited by hand could skip those checks.

### Decision

7. `install.py` from the pinned sc-publish kit is the only owner of release
   workflows. The authored release inputs are `release/sc-publish-pin.toml`,
   `release/sc-publish-consumer-input.json`, and
   `docs/development/sc-publish.md`. `install.py` writes
   `.github/workflows/release*.yml` and the kit release scripts. Those
   outputs are generated files and MUST NOT be hand-edited.
8. Hand-authored publish workflows are forbidden, including a hand-authored
   `.github/workflows/crates-publish.yml`. A workflow of that name is
   allowed only as byte-for-byte `install.py` output.
9. The source archive of each GitHub Release is the source archive GitHub
   generates automatically for the release tag. The kit does not build or
   upload a separate workspace source archive. `release_binaries` stays empty:
   sc-runtime ships crates, the template and the sc-config wheel, and no
   release binaries.

### Rationale

One owner of release workflows, the pinned kit, keeps its version and
visibility checks and publication authorization binding on every release.

### Consequences

Positive: release workflow files stay kit output, and the GitHub Release
carries GitHub's automatic source archive and no release binaries.

Negative: any change to a release workflow waits on a new kit version and a
re-run of `install.py`.

### Alternatives Considered

- A hand-authored publish workflow such as `.github/workflows/crates-publish.yml`.
  Rejected because it would bypass the kit's version and visibility checks
  and publication authorization.

### Implementation

Enforced by: `install.py` output under `.github/workflows/release*.yml`, an
empty `release_binaries` array, and the linux `release_targets` row in
`release/sc-publish-consumer-input.json`.

Phase C shared-version release policy (owner correction, 2026-11-04), retained as evidence:

The owner stated: "I expect we will release all crates every release". Every
public crate therefore participates in the same versioned release. Phase C
publishes sc-config, sc-transport, sc-command, sc-runtime, sc-cron and
sc-cron-commands at 0.2.0; the internal publish=false SQLite helper stays
private. C-3 owns the coherent source/template manifest and lock migration and
canonical kit-input regeneration; c-4 owns actual authorized publication,
existing-kit qualification and registry-only consumer proof.

Historical observation, superseded as a requirement: the pinned canonical kit
b6947ab2e495398a58123c60c0b86b5421f89979 rejected a disposable mixed-version
fixture (config/transport0.1.1 versus tag0.2.0), including disabled publication
rows. That selective probe did not pass. The corrected policy uses the kit's
existing uniform-version model, so selective-publishing enhancement is not a
C1 or release prerequisite. Existing version/visibility checks and publication
authorization remain binding; no hand-written workflow bypass is allowed.

### Related Documents

- [ADR-RUN-0002](#adr-run-0002-thin-template-crates-published-and-named-by-version): the crates; this record is its former points 7-9.
- [REQ-RUN-0702](requirements.md): the releases this kit publishes.

---

## ADR-RUN-0034: Script endpoints: sc-script crate, typed shim, in-process Monty, embedded Python

**Status:** Active
**Version:** 0.14.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr
**Decision Date:** 2026-12-23

### Related Documents

Source: the phase-l anchors (docs/plans/phase-l/anchors.json) and intent (docs/plans/phase-l/intent.md); the owner's embedded-Python rulings of 2026-12-24 (Rand), rulings 1 to 9; architect decisions of pyr 2026-12-24 from plan critical review run-phase-l-ph-s4-c3; the owner's recut 2 and recut 3 (owner, Rand 2026-12-24: "you only need to define the calling api for monty. this is overspecified."); the owner's principle (Rand, 2026-12-24): "you don't need to write wrappers for everything. you act like this is a plug-in." and (Rand, 2026-12-24) "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."

**Architecture Decisions:**

- ADR-RUN-0025 (sc-invoke and monty-invoke are general invocation crates)
- ADR-RUN-0012 (single SQLite writer), ADR-RUN-0011 and NFR-RUN-0002 (no blocking in async code), ADR-RUN-0006 and NFR-RUN-0009 (one error enum per crate)
- NFR-RUN-0204 (no portable query layer)

### Context

Phase-l adds script endpoints: a consumer of sc-runtime writes an endpoint body as a Monty or Python script instead of Rust (ANC-002, Rand: "python and monty"). The problem is where that code lives, how an endpoint is declared, and how a script runs next to the daemon. The forces are: the endpoint must appear on CLI, HTTP and MCP with a schema like any Rust operation (ANC-003, Rand: "Typed shim, then config (Recommended)"); the purpose is rapid prototyping of Python-Rust apps (ANC-001), so a Python call must be cheap, must reach the app's stores and live app data without a wire protocol, and must not need a separate Python environment; Monty is preferred for end users and for untrusted scripts (ANC-018, Rand: "We will want to use monty for end user as much as possible due to performance and memory and startup times. make sure it is a first class citizen and we have solid monty examples."); both kinds get the same capabilities (ANC-020, Rand: "Keep Monty-Python parity in anchors"). Against embedding stand the interpreter lock and the fact that a Python crash ends the process that hosts it (ANC-008). sc-invoke is a one-shot invocation crate and monty-invoke the Monty runner (ADR-RUN-0025). Script code is never rerun: the reruns of a storage transaction (REQ-STO-0112) apply only to Rust closures, and a script owns the transactions on its own connection; queries must run on SQLite, Postgres and MySQL without a portable query layer (NFR-RUN-0204); async code must not block (NFR-RUN-0002, ADR-RUN-0011); and each crate has one error enum (NFR-RUN-0009, ADR-RUN-0006).

### Decision

1. A new crate `sc-script` holds script endpoints (ANC-017, Rand: "sc-script or sc-python? would monty scripting be added to monty-invoke? ... 11. yes"). Monty execution stays in `monty-invoke`.
2. Registration is a typed Rust shim over `sc_command::Ops::add_with_access`, the sibling of `Ops::add` that also takes an `AccessMode` (the signature of `Ops::add` is unchanged), one line per endpoint: the consumer gives Req/Resp Rust types, a name and a script path run by `MontyRunner` or `PythonRunner`. The template's `service` crate exposes one plain async handler function per script op and does not depend on the `server` feature of sc-command; the daemon, which has that feature, registers those handlers with `add_with_access`, so the endpoint is on CLI, HTTP and MCP with its schema from the Rust types (ANC-003). Config-only declaration is a later phase.
3. For Monty, sc-script defines only the calling API: an endpoint names a Monty script, JSON input goes in and JSON output comes out, with timeout and cancel, and the access mode is op metadata. Anything else a Monty script uses comes from host functions the application registers on `MontyRunner`; sc-script provides no built-in Monty storage, config or log host calls.
4. Monty runs in-process through `MontyInvoker` host functions and is the preferred kind and the kind for untrusted scripts (ANC-018).
5. Python runs embedded in the daemon process through pyo3, on one pool of N blocking threads; the application sets N, and a call made when all N are busy fails at once with a saturation error. There is no worker process, no JSON-lines protocol and no vendored Python client package. At its timeout a Python call answers its caller and its thread runs to completion. Python scripts are trusted code with the standing of the app's Rust code.
6. The template CI builds and runs the Python endpoint tests on free-threaded CPython 3.14t. sc-script sets no CPython version floor of its own; pyo3 enforces its own. There is no uv, maturin or wheel requirement.
7. A Python script function is called as `handle(input, conn, objects)`: `input` is the JSON input, `conn` is a driver connection the application opens itself in Python (for SQLite, stdlib `sqlite3`; for Postgres or MySQL, a driver such as psycopg or PyMySQL). Scripts run from the generated `service` crate, as ADR-RUN-0303 requires ("scripts reach stores only through service"): `service` holds `MontyRunner` and `PythonRunner` and supplies `connect` and the app objects, and the daemon only registers the ops and awaits the shutdown of `service`. The application may pass `PythonRunner` an optional Python callable `connect(access, timeout) -> conn`; the runner calls it on the pool thread at call start with the endpoint's access mode and its call timeout in seconds, passes the result as `conn`, and calls `conn.close()` after `handle` returns. With no `connect`, `conn` is `None`. An exception from `connect()` fails the call with `ScriptError::Script` and `handle` is not called; an exception from `close()` after a successful `handle` fails the call with `ScriptError::Script`; a return value of `handle` that is not JSON fails the call with `ScriptError::Script`. sc-script and the template add no Rust bridge or wrapper around the connection, and `objects` are the app objects. The script runs raw SQL on `conn` freely, including its own transactions. There is no `ctx`, no store wrapper, no store lookup by name, no batch transaction API and no config or log API.
8. The application supplies app objects for Python, read live with no copy and `Send + Sync`, and registers host functions for Monty. sc-script adds no mutating flag and no runtime builder.
9. `sc-invoke` stays one-shot; it gains no endpoint, pool or host-API code.
10. Dropped by recut 3: sc-script has no transaction API; a Python script controls transactions on its own connection.
11. Dropped by recut 2 (owner, Rand 2026-12-24: "you only need to define the calling api for monty. this is overspecified."): named custom queries for Monty; sc-script has no Monty storage calls.
12. Monty app host functions are async, with no `block_on`: at a Monty `FunctionCall` the invoker leaves the blocking worker, awaits the host function and resumes the script. Python calls run on their own blocking threads, never on an async worker.
13. `sc-script` has one error enum, `ScriptError`.
14. Dropped by recut 3: a Python script has no host calls to refuse after a timeout or cancel; its thread runs to completion.
15. Dropped by recut 3: there is no Python shutdown grace; Python threads still running end when the process exits. Only Monty has a shutdown API: `MontyRunner::shutdown` returns after every Monty call has stopped and a held Monty call stopped by shutdown returns `ScriptError::ShutDown`, and later Monty calls fail with `ScriptError::ShutDown`; `PythonRunner` has none (architect ruling, pyr, 2026-12-24). Python threads keep running after cancel or timeout; cancel ends only the caller's await.
16. The Python thread pool is shared by all Python endpoints and bounds load; there are no per-endpoint caps, reserved threads or timing hooks.
17. Read-only is the connection itself: SQLite opened with `sqlite3.connect("file:<db>?mode=ro", uri=True)`, or a Postgres or MySQL connection URL with a role holding only read privileges; the server refuses writes. sc-script parses no SQL, has no statement guard and makes no access checks. The generated template's example opens only the read-only SQLite connection (`file:<db>?mode=ro`) and wires no read-write Python connection, so the template keeps ADR-RUN-0201's single writer of the local store. A read-write `connect(access, timeout)` is the application's choice, which the template documents: the documented recommendation is to open it with `timeout=<timeout>` as its busy timeout; such a connection is a second writer beside the daemon's writer lane (ADR-RUN-0012), which SQLite WAL allows, and contention reaches the script as `sqlite3.OperationalError` "database is locked". This places no rule on what the consumer's scripts do.

### Rationale

Amended 2026-12-24 by the owner (Rand), embedded Python: the owner reversed the out-of-process choice of ANC-008. Embedding removes process startup, pipe serialisation, the JSON-RPC bridge and pool supervision, and lets Python reach stores and live app data directly, which is the rapid-prototyping goal (ANC-001). Free-threaded CPython removes the interpreter-lock serialisation that made embedding slow. The crash risk is accepted by treating Python as trusted code, like the app's Rust code, while untrusted scripts use Monty. Handing a read-only connection to a read-only call makes the database server the enforcer, with no SQL parsing. Monty runs in-process because the owner prefers it for performance, memory and startup times (ANC-018). Registering through `sc_command::Ops::add_with_access`, the sibling of `Ops::add`, reuses the existing operation path (ANC-003). A separate crate keeps `sc-invoke` a small one-shot invoker (ADR-RUN-0025). Script code is never rerun; the transaction reruns of REQ-STO-0112 apply only to Rust closures, and a script owns the transactions on its own connection. Async Monty host calls and blocking Python threads keep the daemon's async workers free (NFR-RUN-0002, ADR-RUN-0011). One `ScriptError` follows the one-error-enum rule (NFR-RUN-0009, ADR-RUN-0006). Amended 2026-12-23 in phase-l (records pass 1, rulings R1, R2, R4, R9, R10). Amended 2026-12-24 by the architect (pyr, plan critical review run-phase-l-ph-s4-c3), points 6, 8 and 14 to 17: logging the GIL state and testing both builds catches a C extension that silently serialises calls; dropping the host-call task and failing later host calls means a timed-out script cannot commit writes after its caller is answered; a bounded shutdown grace means a runaway script cannot hang shutdown; naming the endpoints that hold threads makes saturation diagnosable without per-endpoint reserved threads (points 8, 14 and 15 of this amendment were later dropped by recut 3). Amended 2026-12-24 by the owner's recut 2 (owner, Rand 2026-12-24: "you only need to define the calling api for monty. this is overspecified."), points 3, 7, 10, 11, 16 and 17: sc-script defines only what it must, the calling API, and leaves store, config and log access for Monty to the application's host functions; dropped from phase l are hot reload, the case-table contract helper, per-endpoint concurrency caps, config access levels and secrets, built-in script logging, the sqlx read-only transaction mode and the SQL statement guard. A read-only connection replaces the statement guard because the server already refuses writes on it. Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."), points 6, 7, 8, 10 and 14 to 17: a Python script gets its input, a plain connection and the app objects, and nothing else; the mutating flag, runtime builder, timing hooks, shutdown grace, host-call refusal after cancel and GIL startup log are dropped. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."), points 5, 6 and 15: the application sets the Python thread count with no default; sc-script sets no CPython version floor, has no registration limit on the call timeout, and only `MontyRunner` has a shutdown API; sc-script depends only on `sc-command`, `monty-invoke` and optional `pyo3`; read-only on Postgres and MySQL is a role the application configures, documented and not tested in the template. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24, reversible, to be reported to Rand) under the owner's principle (Rand, 2026-12-24: "you simply get a read-only db-connection or a read-write db-connection. Done" and "you don't need to write wrappers for everything"), points 7 and 17: `conn` is a real driver connection the application opens in Python, with no Rust bridge; script code is never rerun, so the single-transaction-call rerun argument is withdrawn. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24, plan critical review s5-c5), points 6, 7 and 17: the optional `connect(access)` callable gives `PythonRunner` the call's connection and closes it after the call; a read-write SQLite connection is a second WAL writer with its own busy timeout; the GIL-declaration sentence is removed because no pyo3 module exists (the template's cache is a pyclass built with `sc_script::pyo3`); REQ-STO-0104, REQ-DBSQ-0101 and REQ-DBSX-0004 no longer govern this ADR, because script code is never rerun and uses no Rust raw-SQL seam. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24, plan gate run-phase-l.32), points 7, 15 and 17: scripts run from the generated `service` crate, which holds both runners, as ADR-RUN-0303 requires; `connect` also receives the call timeout, which is the SQLite read-write busy timeout; the Python failure cases of `connect`, `close` and a non-JSON return are `ScriptError::Script`; a Monty call held at shutdown returns `ScriptError::ShutDown`. Amended 2026-12-24 in phase-l (architect ruling pyr, plan gate run-phase-l.37/.45), point 2: script ops register through `Ops::add_with_access`; `service` exposes plain async handlers and the daemon registers them. Amended 2026-12-24 in phase-l (architect ruling pyr, plan task run-phase-l.66), point 17: the template's example wires only the read-only SQLite connection, keeping one writer of the local store; a read-write connection and its busy timeout are a documented application choice. Amended 2026-12-27 (phase-m records pass 4): the transaction-rerun citation is REQ-STO-0112, the record that owns reruns after a write conflict, in place of REQ-STO-0104.

### Consequences

**Positive:**

- Script endpoints appear on CLI, HTTP and MCP with typed schemas, like Rust operations.
- A Python call pays no process startup and no serialisation over pipes.
- Python calls run in parallel on a free-threaded build.
- Python scripts read stores and live app data directly, with no protocol or client package to maintain.
- No uv, maturin or wheel step in a generated project.
- The database itself enforces read-only Python calls.
- No host call blocks an async worker thread.
- sc-script stays small: Monty has only a calling API, Python gets a plain connection, and the app decides what a script may reach.

**Negative:**

- A segfaulting C extension or `os._exit` in a Python script ends the daemon.
- A timed-out Python call keeps its pool thread until it finishes, so a runaway script reduces pool capacity until it returns, or until process exit if it never returns.
- With no per-endpoint caps or reserved threads, one endpoint's slow scripts can saturate the pool for all Python endpoints.
- A C extension that re-enables the GIL makes Python calls run one at a time.
- A timed-out or cancelled Python script keeps running on its connection and can still commit writes after its caller is answered.
- Shutdown does not wait for Python threads; they end when the process exits.
- Python threads keep running after cancel or timeout; cancel ends only the caller's await.
- The generated template opens only a read-only Python SQLite connection, so it keeps the single writer of the local store (ADR-RUN-0201); an application that adds a read-write `connect` adds a second writer beside the daemon's writer lane, and under contention its script sees `sqlite3.OperationalError` "database is locked" after its busy timeout.
- CI proves Python endpoints only on CPython 3.14t; other builds are not tested by the template.
- The daemon binary links CPython, which grows it and ties it to a CPython build.
- Monty has no built-in store, config or log access; an app that wants a Monty script to reach them writes host functions.
- Read-only on Postgres and MySQL needs the application to open its driver connection with a read-only role URL; the template documents this and does not test it.
- A read-write connection is unguarded: a script's own transaction and session statements are trusted, not refused.
- Raw SQL is engine-specific, so a consumer supporting several engines writes it once per engine.
- Every endpoint still needs a Rust shim line and Rust Req/Resp types until config-only declaration lands.
- `monty-invoke` gains async host function support, which is new code in that crate.

### Alternatives Considered

#### Alternative 1: Out-of-process Python over a JSON-lines bridge

**Description:**

Run Python per call or on a pool of worker processes, exchanging JSON-RPC 2.0 messages as JSON lines over stdin and stdout (the decision of this record until 2026-12-24).

**Pros:**

- A Python crash or hang ends a child process, not the daemon.

**Cons:**

- Process startup or pipe serialisation on every call.
- Needs a wire protocol, a Python client package, worker supervision and a Python environment manager.
- Python cannot read live app data without copying it over the wire.

**Why Rejected:**

The owner reversed it on 2026-12-24: the cost and the code it needs outweigh crash isolation, which Monty provides for untrusted scripts.

#### Alternative 2: Separate Python thread pools by access mode, or a CRUD wrapper API for Python

**Description:**

Keep read-only and read-write thread pools apart, or give Python typed CRUD calls.

**Pros:**

- Pool separation isolates writers; a CRUD API hides SQL dialects.

**Cons:**

- More pools to size; a wrapper API to build and keep in step with raw SQL.

**Why Rejected:**

Owner ruling 9 (2026-12-24): one thread pool, access set by the handle supplied, and no CRUD wrapper for Python.

#### Alternative 3: Extend sc-invoke with endpoints

**Description:**

Add endpoint registration, the host API and pools to `sc-invoke`.

**Pros:**

- No new crate.

**Cons:**

- Turns a one-shot invoker into a long-lived endpoint runtime that every sc-invoke dependent would carry.

**Why Rejected:**

sc-invoke is a one-shot invocation crate used by sc-cron and monty-invoke (ADR-RUN-0025); endpoint, pool and host code would burden every dependent.

#### Alternative 4: Name the crate sc-python

**Description:**

Call the new crate `sc-python`.

**Pros:**

- Names the Python half plainly.

**Cons:**

- Misnames a crate whose preferred kind is Monty.

**Why Rejected:**

The crate serves Monty and Python at parity with Monty preferred (ANC-018, ANC-020); the owner chose `sc-script` (ANC-017).

#### Alternative 5: Built-in Monty host API and a SQL statement guard

**Description:**

Give Monty built-in storage, config and log host calls behind a `GuardedHost`, and enforce read-only on Postgres and MySQL with a read-only transaction mode plus a guard that refuses transaction-control and session statements (this record's decisions 3 and 17 until recut 2).

**Pros:**

- Monty scripts reach stores, config and logs without app code; one connection pool serves readers and writers.

**Cons:**

- Specifies and maintains an API and a statement parser that apps may not need.

**Why Rejected:**

The owner's recut 2 (Rand, 2026-12-24): "you only need to define the calling api for monty. this is overspecified." App host functions supply what a Monty script needs, and a read-only connection lets the server refuse writes without a guard.

## ADR-RUN-0003: Crate dependency graph and the `server` cargo feature

**Status:** Active  
**Version:** 0.7.1
**Last Updated:** 2026-12-27
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19: independent crates stated by the owner; the `sc-runtime-desktop` row is the owner's decision of 2026-12-19 ("new desktop crate adr approved", plan phase-j P8 and section 2); the `server` feature is stated in the design's repository layout. That the feature is off by default, the forbidden-edge lists, the testing rule in point 7 and the build-selection scope in point 8 are decided in this document  

### Context

Amended 2026-12-27 (owner, phase-m, ANC-003): the sc-error/1 document replaces the `OpError` wire form; `sc-command` depends on `sc-error-http` (ANC-009). Amended 2026-12-27 (phase-m, architect decisions D7 and D12): `sc-config-py` and `sc-script` depend on `sc-error-py`, `sc-invoke` depends on `sc-error`, and the extension modules are not workspace members, so the `sc-error-http` row is removed. Amended 2026-12-27 (phase-m pass 3, D25): feature-gating checks cite NFR-TRN-0007 and NFR-TRN-0008.

Two properties pull against each other. Each of `sc-config`, `sc-transport`
and `sc-command` must be usable alone by programs that are not sc-runtime
daemons, and both the generated daemon and the generated CLI use
`sc-transport` and `sc-command`. Yet a CLI binary must not link Axum, rmcp or
sqlx, while the server-side halves of those two crates need Axum and rmcp.

Cargo unifies features across every package selected in one build. A cargo
feature therefore separates client and server code only when the CLI is built
as its own selection.

### Decision

1. Workspace-internal edges and forbidden edges.
   This table mirrors [REQ-RUN-0005](requirements.md), which owns it:

   | Crate | Workspace crates it depends on | Forbidden edges (`forbidden_edges`) |
   |---|---|---|
   | `sc-config` | none | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types`, `tokio` |
   | `sc-config-py` | MUST: `sc-config` with its `yaml` and `toml` cargo features; extension module `sc-error-py` (D12). No workspace crate depends on `sc-config-py` | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-cron-commands` |
   | `sc-transport` | none | `sc-config`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types` |
   | `sc-command` | MUST: extension module `sc-error-http` (ANC-009, ANC-011) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sc-observability`, `sc-observability-otlp` |
      | `sc-runtime` | MUST: `sc-transport` with its `server` cargo feature, `sc-command` with its `server` cargo feature, and `sc-observability-types` for injected canonical events. The edge `sc-runtime` -> `sc-config` is absent | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-storage`, `sc-cron`, `sqlx` (cargo tree; not a workspace member), `sc-observability`, `sc-observability-otlp` |
   | `sc-storage` | none ([ADR-RUN-0023](architecture.md)) | every workspace crate, `rusqlite`, `sqlx` |
   | `sc-runtime-db-sqlite` | MUST: `sc-storage` ([ADR-RUN-0023](architecture.md)) | `sc-runtime-db-sqlx`, `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`. `sqlx` is absent and is checked with `cargo tree`, because it is not a workspace member |
   | `sc-runtime-db-sqlx` | MUST: `sc-storage` ([ADR-RUN-0023](architecture.md)) | `sc-runtime-db-sqlite`, `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`. The `sqlx` SQLite driver is absent and is checked with `cargo tree` |
   | `sc-cron` | MUST: `sc-invoke` ([ADR-RUN-0025](architecture.md)); registry `sc-observability-types`; `sc-storage` with its `async` cargo feature for the schedule store (PRD-CRON-2); TEMPORARY `sc-command` at the shared workspace version, defaults off/no features, for the contract (ADR-RUN-0017) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite` as a normal dependency (dev-dependencies for tests are permitted, [REQ-CRON-0101](sc-cron/requirements.md)), `sc-observability`, `sc-observability-otlp`. `sqlx` is absent and is checked with `cargo tree` |
   | `sc-invoke` | none; its dependencies are crates.io only (`async-trait`, `process-wrap`, `sc-error`, `serde`, `serde_json`, `tokio`, `tokio-util`). Allowed dependents: `sc-cron`, `monty-invoke` | none declared (`forbidden_edges = []` in `boundaries/sc-invoke/sc-invoke.toml`) |
   | `monty-invoke` | MUST: `sc-invoke` ([ADR-RUN-0025](architecture.md)) | none declared (`forbidden_edges = []` in `boundaries/monty-invoke/monty-invoke.toml`) |
   | `sc-script` | MUST: `sc-command` and `monty-invoke`; extension module `sc-error-py` (D12); optional `pyo3` ([ADR-RUN-0034](architecture.md)) | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-runtime`, `sc-cron`, `sc-storage`, `sc-observability-types`, `sc-invoke`, `sc-config`, `sc-transport`. Python runs embedded through the optional `pyo3` dependency (ADR-RUN-0034, amended 2026-12-24 by the owner, embedded Python). `sc-storage` and `sc-observability-types` removed 2026-12-24 by architect ruling (pyr): a script gets a plain connection and the app's own objects, so sc-script needs neither |
   | `sc-runtime-desktop` | MUST: `sc-transport` and `sc-command` with default features; crates.io `tauri` 2. Allowed normal dependent: the generated `desktop` crate only; the generated `daemon` crate takes it as a dev-dependency (ADR-RUN-0303 point 9) | `sc-runtime` as a normal dependency (a dev-dependency for its tests is permitted) |

The extension modules `sc-error-http`, `sc-error-cli` and `sc-error-py` are
not workspace members (D7, ANC-011): each is a self-contained crate folder
with its own workspace, so it has no row and no boundary manifest, and an edge
to one appears only in the depending crate's cell.

`sc-observability-types` is allowed on `sc-command`, `sc-runtime` and
`sc-cron`; command temporarily owns the contract and runtime/cron construct canonical events from the published values.
The table lists the full forbidden-edge policy. Manifest `forbidden_edges`
list only workspace-member targets in that lint tree; crates.io names use
criterion 5 `cargo tree` checks (see sprint a-1 evidence). sc-lint 0.8.0
cannot fail a crates.io edge, so direct-depth cargo-tree checks prove that
`sc-runtime` and `sc-cron` contain the types crate but not the full runtime.
`allowed_dependents` is empty for `sc-config-py`, `sc-runtime`,
`sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron` and `sc-script`; it is `sc-script` for `monty-invoke`; it is `sc-cron` and `monty-invoke` for `sc-invoke`, and `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-cron` for `sc-storage` (amended 2026-12-07, phase-h; `sc-script` added 2026-12-23, phase-l, and removed 2026-12-24, ADR-RUN-0034); it is `sc-config-py` only for
`sc-config` ([ADR-CFG-0003](sc-config/architecture.md) decision 6), `sc-runtime` and
`sc-runtime-desktop` for `sc-transport`, and `sc-runtime-desktop` plus, temporarily
under ADR-RUN-0017, `sc-runtime` and `sc-cron`, plus `sc-script`, for `sc-command`. The
edge `sc-runtime` -> `sc-config` is absent. It is not an `allowed_dependents`
entry. `boundaries/sc-runtime/sc-runtime.toml` lists it under `forbidden_edges`.

Proposed amendment (phase-n D14), pending owner ratification: `sc-ai` depends on `sc-invoke`, `sc-storage` and `sc-command` ([ADR-AI-0001](sc-ai/staging/ADR-AI-0001/architecture.md)), and the allowed dependents of `sc-invoke` gain `sc-ai` ([REQ-RUN-0005](requirements.md)).

2. `sc-config`, `sc-transport` and `sc-command` MUST NOT depend on one
   another, because each must be usable without the others. `sc-runtime` MUST
   be the only assembly crate depending on the other three; the sole temporary
   exception is cron -> command under ADR-RUN-0017. `sc-runtime-desktop` is a
   desktop shell, not an assembly crate: it depends on `sc-transport` and
   `sc-command` only and has no normal edge to `sc-runtime`.
3. The allowed third-party dependencies of each crate are owned by that
   crate's NFR and are not restated here:
   [NFR-CFG-0002](sc-config/requirements.md) for `sc-config`,
   [NFR-TRN-0001](sc-transport/requirements.md) for `sc-transport`,
   [NFR-CMD-0001](sc-command/requirements.md) for `sc-command`,
   [NFR-RT-0003](sc-runtime/requirements.md) for `sc-runtime`.
4. Server-side code MUST sit behind a cargo feature named `server`: in
   `sc-transport`, listener binding for `axum::serve` over UDS or TCP; in
   `sc-command`, the conversion of `Envelope<T>` into an axum response and
   into an rmcp `CallToolResult`. `axum` in `sc-transport`, and `axum` and
   `rmcp` in `sc-command`, MUST be optional dependencies enabled only by that
   feature.
5. The `server` feature MUST be off by default in both crates (decided in this
   document).
6. `sc-runtime` MUST enable `server` on both crates. A generated `cli` crate
   MUST NOT enable `server` on either crate and MUST NOT depend on
   `sc-runtime` as a normal (non-dev) dependency; the rule and its scope are
   owned by [NFR-RUN-0001](requirements.md). The full crate graph of a
   generated project is [ADR-RUN-0303](architecture.md).
7. Feature-gated code MUST be tested both with and without
   `--features server` (decided in this document). The `just test` recipe of
   [REQ-RUN-0004](requirements.md) runs `cargo test -p <crate>` with default features for
   each of the four crates, and `cargo test -p sc-transport --features server`
   and `cargo test -p sc-command --features server`.
8. The property "a CLI links none of axum, rmcp or sqlx" is defined for a CLI
   built as its own selection, `cargo build -p <project>-cli`
   ([NFR-RUN-0001](requirements.md), which owns the property and its criterion).
   v0.1 rendered that package as `cli`. Amended 2026-10-25.

The edge `sc-runtime` -> `sc-config` is absent. `sc-runtime` does not depend
on `sc-config` and does not load configuration
([NFR-RT-0002](sc-runtime/requirements.md)).

### Rationale

Sprint a-1 measured both selections on `examples/spike` and closed this
question. `cargo build -p cli` is the normative selection measured on that
spike. The generated package name is now `<project>-cli`
([NFR-RUN-0001](requirements.md)). Amended 2026-10-25. A workspace-wide
build is exempt from the property in point 8. Splitting `sc-transport` and
`sc-command` into client and server crates is rejected for v0.1. a-6 owns
the generated-project check `cargo tree -p cli -e normal`. a-5 does not run
that command. The measurement is the sprint a-1 evidence record.

`sc-runtime-desktop` has no normal edge to `sc-runtime` because hosting is a
closure the application supplies, so the crate never names the application's
assembly (plan phase-j P8).

### Consequences

A CLI built with `cargo build -p cli` depends on the default builds of
`sc-transport` and `sc-command` and links none of axum, rmcp or sqlx. A
workspace-wide build is exempt. The client/server crate split is rejected
for v0.1.

A shared concept cannot be shared by adding an edge between two standalone
crates. `TransportError::DaemonNotRunning` is owned by
[ADR-TRN-0003](sc-transport/architecture.md). The failure document is the
sc-error/1 document ([REQ-CMD-0002](sc-command/requirements.md)). The Phase A decision
for the daemon-not-running code is point 5 of
[ADR-RUN-0004](architecture.md). This ADR does not restate those field
types.

Cost: `sc-lint-boundary` cannot express "axum only with `server`": its manifest
format has no cargo-feature key. Feature-conditional dependencies are checked
with `cargo tree`, and wrapper-type rules by `arch-qa` review.

`sc-runtime-desktop` reaches a daemon through `sc-transport` and receives a
failure as the sc-error/1 document in an `sc-command` envelope, without
linking `sc-runtime`. Cost: its tests
need `sc-runtime`'s test fixture as a dev-dependency, and the boundary
manifests of `sc-transport` and `sc-command` gain it as an allowed dependent.

### Alternatives Considered

- Splitting each of the two crates into a `-client` and a `-server` crate.
  Rejected for v0.1. It doubles the crates to publish and version. Sprint a-1
  measured workspace unification and the normative selection stays
  `cargo build -p cli`, with workspace-wide builds exempt.
- Letting `sc-command` depend on `sc-transport` so they can share the
  daemon-not-running error. Rejected because neither crate would then be
  usable alone.

### Implementation

Enforced by: the boundary manifests `boundaries/<crate>/*.toml`, checked
by `sc-lint-boundary` through `just lint`, for the inter-crate edges and
forbidden edges of point 1 and for each crate's public facade list, and for
nothing else. The manifest format, observed in the sc-lint repository, is
TOML with `boundary_id`, `owner_package`, `[public] facade`,
`[implementation]`, `[composition] roots`, `[dependencies]` holding
`allowed_dependents`, `allowed_dependencies` and
`forbidden_edges = ["a -> b"]`, and `[references]`; it has no cargo-feature
key. Feature-conditional dependencies (point 4) are enforced by `cargo tree`
checks of this form, owned by [NFR-TRN-0007](sc-transport/requirements.md) (`server`
gating in `sc-transport`), [NFR-TRN-0008](sc-transport/requirements.md) (its tests with
and without `server`) and [NFR-CMD-0001](sc-command/requirements.md):
`cargo tree -p <crate> -e normal --prefix none` prints no line beginning with
`axum ` or `rmcp ` (the name followed by a space). For the generated `cli`
crate the check is owned by [NFR-RUN-0001](requirements.md): the same command with
`-p cli` prints no line beginning with `axum `, `rmcp ` or `sqlx `. Point 7 is
enforced by the `just test` recipe ([REQ-RUN-0004](requirements.md)).

### Related Documents

- [NFR-RUN-0001](requirements.md): a CLI binary built as its own selection links none of
  axum, rmcp or sqlx. Workspace-wide builds are exempt. a-6 owns
  `cargo tree -p cli -e normal`.
- [REQ-RUN-0002](requirements.md): each crate is an independent deliverable.
- [REQ-RUN-0004](requirements.md): what `just test` runs, with and without `server`.
- [REQ-RUN-0005](requirements.md): owner of the workspace-internal and forbidden edges; a
  boundary manifest per crate, enforced by `sc-lint-boundary`.
- [NFR-CFG-0002](sc-config/requirements.md): allowed third-party dependencies of `sc-config`.
- [NFR-TRN-0001](sc-transport/requirements.md): allowed third-party dependencies of
  `sc-transport`.
- [NFR-TRN-0007](sc-transport/requirements.md): axum in `sc-transport` only behind `server`.
- [NFR-TRN-0008](sc-transport/requirements.md): `sc-transport` is tested with and without `server`.
- [NFR-CMD-0001](sc-command/requirements.md): allowed third-party dependencies of
  `sc-command`; axum and rmcp only behind `server`.
- [NFR-RT-0003](sc-runtime/requirements.md): allowed dependencies of `sc-runtime`, the only
  assembler.
- [ADR-CFG-0003](sc-config/architecture.md): keeps reload, notification and async out of
  cargo features in `sc-config` because of feature unification. The only
  features of `sc-config` are the optional file-format parsers `yaml` and
  `toml`. Workspace-wide builds of a generated project are exempt from the
  CLI link rule.
- [ADR-RUN-0303](architecture.md): the crate graph of a generated project.

---

## ADR-RUN-0004: `sc-observability` is initialised by the project, not wrapped

**Status:** Active  
**Version:** 1.3.1
**Created:** 2026-09-19
**Last Updated:** 2026-12-27
**Decision Date:** 2026-09-19  

### Context

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003; ruling pyr R1): `sc-command` carries no `ErrorCode` and no `suggested_action`; hints are declared on the code, and point 5 is restated. Amended 2026-12-27 (phase-m pass 2): point 3 no longer says error remediation stays on `sc-command`; recovery text is a hint declared on an sc-error code ([ADR-CMD-0004](sc-command/architecture.md)).

Source: sc-runtime design, 2026-09-19, stated by the owner. This ADR amends ADR-TRN-0003 (the Phase A `DaemonNotRunning` field inventory). Amended 2026-12-23 in phase-l (architect ruling, pass 2): point 3 also allows `sc-observability-types` on `sc-script`, for the `CanonicalLog` port only, matching the crate graph and ADR-RUN-0034. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): that allowance is withdrawn; sc-script has no log API, and a script logs through the logger the application passes to it.

The initial 0.1.1 release uses the planned registry 1.5.0 shim profile in
[ADR-RUN-0017](#adr-run-0017-initial-release-observability-shim). Published 1.5.1
and direct upstream Arc coercion are future cleanup requirements, not initial
publication prerequisites. Current local development packages must be removed
before initial publication. Application construction/flush/shutdown remains
owned by the generated daemon.
Every generated daemon uses the full runtime. The tempting design is to have
`sc-config` or `sc-runtime`
initialise it. That would make those crates depend on the observability
stack, so `sc-config` could no longer be used by a program that does not use
`sc-observability`, and observability would in turn be tied to how config is
loaded.

### Decision

1. Library crates MUST NOT depend
   on `sc-observability` or on its OTel export crate `sc-observability-otlp`.
2. Library crates MUST NOT wrap `sc-observability`, re-export it, or define
   logging wrapper functions. ADR-RUN-0017 permits only the temporary neutral
   command contract and private generated-application adapter.
3. `sc-observability-types` is allowed on `sc-command`, `sc-runtime`
   and `sc-cron`. Runtime and cron use only the command-owned
   `CanonicalLog`/`SharedCanonicalLog` port and canonical published event types.
   It is not allowed on `sc-config` or `sc-transport`. The logging runtime
   and OTel export stay forbidden on all library crates.
4. The generated `daemon/src/main.rs` MUST, in this order: load config with
   `sc-config`; initialise `sc-observability` directly with plain values
   taken from that config; then call `sc_runtime::Daemon::builder()`.
   Initial release uses real registry `=1.5.0` logger/types and the private
   inline adapter under ADR-RUN-0017; future upstream cleanup removes it.
5. `TransportError::DaemonNotRunning` is owned by
   [ADR-TRN-0003](sc-transport/architecture.md). It is the `sc-transport`
   code `DAEMON.NOT_RUNNING` with the endpoint; its cause is the
   `sc_error::Error` source. It does not carry
   `sc_observability_types::ErrorCode` or `Remediation`. It reaches the
   generated CLI as `sc_error::Error` through `?`; `sc-command` has no
   constructor for it, no `ErrorCode` and no `suggested_action`, and does not
   depend on `sc-transport`. Recovery advice is the hints declared on each
   code with `sc_error::error_codes!`. a-3 consumes this decision and does not add
   `sc-observability-types` to `sc-transport`.

### Rationale

- Initialising `sc-observability` in the generated daemon, from plain config values, keeps every library crate free of the observability stack, so `sc-config` stays usable by a program that does not use `sc-observability`, and observability is not tied to how config is loaded.
- Allowing only `sc-observability-types`, and only the command-owned `CanonicalLog` port and published event types, lets `sc-runtime` and `sc-cron` emit canonical log events without the logging runtime or OTel export.

### Consequences

`sc-config` has no observability dependency and can be used in any Rust
program. A project chooses its own log sinks and adds the OTel export crate
itself if it wants export.

Library lifecycle events use direct injected `LogEvent` emission; no
`tracing` bridge into `sc-observability` is assumed or added.

The cost: every generated daemon carries its own observability initialisation
in `daemon/src/main.rs`, in the order point 4 fixes, and a project that wants
OTel export must add `sc-observability-otlp` itself. A library crate cannot log
through `tracing` into `sc-observability`; it must be handed the
`CanonicalLog` port, which each composition root has to wire.

### Alternatives Considered

- `sc-runtime` (or `sc-config`) initialising `sc-observability` for the
  project. Rejected because it makes the library crates depend on the
  observability stack and removes the project's control over sinks.
- A logging facade defined inside these crates. Rejected because it is a
  wrapper this repository would maintain over a crate that is already the
  standard.

### Implementation

**Key Components:**

- Enforced by: `forbidden_edges` entries for `sc-observability` and
`sc-observability-otlp` in each library crate's boundary manifest under
`boundaries/<crate>/` (the forbidden-edge table is owned by
[REQ-RUN-0005](requirements.md)), checked by `sc-lint-boundary` through `just lint`;
`arch-qa` review of points 2 and 3 and of the generated `daemon/src/main.rs`
for the order in point 4.

### Related Documents

- [REQ-RUN-0005](requirements.md): owner of the forbidden-edge table; `sc-observability`
  and `sc-observability-otlp` are forbidden for all library crates.
- [REQ-RUN-0309](requirements.md): the generated daemon uses caret-compatible
  initial `=1.5.0` bridge requirements; its lockfile proves registry identity.
- [NFR-CFG-0002](sc-config/requirements.md): `sc-config` has minimal dependencies and none on
  observability.
- [NFR-CMD-0002](sc-command/requirements.md): `sc-command` takes only types from
  `sc-observability-types`.
- [NFR-RT-0002](sc-runtime/requirements.md): `sc-runtime` has no sqlx or observability
  dependency and does not load configuration.

---

## ADR-RUN-0005: Lint and `just` infrastructure belong to sc-lint

**Status:** Active  
**Version:** 1.3.0
**Last Updated:** 2026-12-24
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19: the shared `just` system and the inverted sc-lint hand-off stated by the owner. Sprint a-1 retired the placeholder `Justfile` and the prototype-handoff order and recorded the historical sc-lint 0.8.0 consumer install. The active consumer contract is the sc-lint version [REQ-RUN-0307](requirements.md) states. Former point 6 (the standard sc-lint setup for this repository's own crates) moved to [ADR-RUN-0029](#adr-run-0029-this-repositorys-own-crates-are-linted-by-the-standard-sc-lint-setup) on 2026-12-20.

Every SC repository exposes the same base `just` commands, and Rust
repositories run a standard sc-lint setup behind them; the sc-lint repository
is the source of truth for both. An earlier scaffold plan also wanted
adapter-drift enforcement: tooling that keeps the REST, MCP and CLI views of
an operation in step. Building that tooling here, together with boundary
rules and `just` modules inside the template, would duplicate what sc-lint
owns and freeze a copy of it into every generated project, where it can never
be upgraded.

### Decision

1. `template/` MUST NOT contain copied maintainer lint/boundary configuration,
   adapter-drift tooling, or `just` modules, except the generated project's own `api_snapshots` test, `api_bless`
   example and `api-bless`/`api-check` recipes (phase-j intent A5; decisions
   run-phase-j.177 and run-phase-j.247). The narrow fresh-install exception
   below permits configuration-derived application boundary inventory and
   the three REQ-RUN-0307 analyzer invocation declarations, and
   `template/sc-lint.toml` may also hold the generated project's own
   consumer-owned verification entries: the lint entries `fmt`, `clippy` and `view-build` and the test entries `workspace`, `schema-stale`, `ui-unit`, `ui-types`, `parity` and `scripts` (decision
   run-phase-j.269; `scripts`, the generated pytest suite of the script endpoints,
   amended 2026-12-23 in phase-l), and, only when `script_endpoints` is true, the lint entry `pyright`, which runs `pyright --strict scripts/` (owner ruling, Rand 2026-12-24: "Make sure python runs pyright (type checking) ... all examples must use it"; amended 2026-12-24 in phase-l; a `sc-lint.toml` entry, not a `just` module). `sc-lint.toml` is the
   consumer pin. It is not a hand-written clippy, rustfmt, deny, or
   `boundaries/` policy.
2. This repository MUST NOT build surface-snapshot or adapter-drift tooling,
   except the generated project's own `api_snapshots` test, `api_bless`
   example and `api-bless`/`api-check` recipes (phase-j intent A5).
3. A generated project gets its `just` and lint install from sc-lint.
   The install command is `sc-lint init --just`. The template commits
   `template/sc-lint.toml`, with the `minimum_version` that
   [REQ-RUN-0307](requirements.md) states, and
   `template/.sc-lint/bootstrap.py`.
4. The public recipes are `setup`, `lint`, `test`, and `upgrade`. The
   consumer-owned recipes MUST survive repeated `sc-lint init`
   (amended 2026-12-07: the template no longer ships `db-prepare`).
   SDK custom profiles and edits to external boundary policies MUST also
   survive repeated native initialization and the public setup/upgrade flow.
   a-6 owns the generated consumer install.
5. The placeholder `Justfile` and the prototype-handoff order are retired.
   There is no step that generates prototype repositories so the sc-lint team
   can build an install from them, and no later deletion of a placeholder
   `Justfile`.
6. Moved to [ADR-RUN-0029](#adr-run-0029-this-repositorys-own-crates-are-linted-by-the-standard-sc-lint-setup).

### Rationale

sc-lint owns the lint rules and the `just` system, so a generated project that
installs them from sc-lint upgrades with sc-lint, while a copy rendered by the
template would freeze the rules of its birth date.

### Consequences

When sc-lint's rules or the standard `just` system change, generated projects
pick that up from `sc-lint init` and nothing in this repository's hand-written
lint policy changes, because the template does not carry one. The consumer
pin is `template/sc-lint.toml`. Consumer-owned recipes survive a later init
(amended 2026-12-07: `db-prepare` removed). a-6 owns the generated install.

The cost: every lint or `just` change for a generated project waits on an
sc-lint release, and a defective release blocks it; sc-lint 0.8.4 rejected a
repeated `sc-lint init --just` on a customized consumer until 0.8.6 (see
Implementation). Nothing in this repository keeps the REST, MCP and CLI views
of an operation in step, beyond the generated project's own A5 snapshot test.

### Alternatives Considered

- Snapshot files of `openapi.json`, MCP `tools/list` and the clap command
  model kept in this repository to detect drift. Rejected because it is custom
  tooling for a lint concern that sc-lint owns.
- Lint configuration and `just` modules rendered by the template. Rejected
  because a rendered copy cannot be upgraded when sc-lint's rules change.

### Implementation

Enforced by: [NFR-RUN-0006](requirements.md), checked by inspecting the contents of
`template/` for lint configuration, boundary rules and `just` modules;
`req-qa` on [REQ-RUN-0307](requirements.md) (the sc-lint consumer install).

Phase C fresh-install qualification (2026-11-04), retained as evidence:

The generated consumer needs its own default boundary policy: derive one active
record per selected application crate, with outgoing `allowed_dependencies`
and incoming `allowed_dependents` restricted to actual selected direct edges
from ADR-RUN-0303. Include api-types/service/daemon/CLI and only selected store
and MCP components; never list absent optional owners or permissions. The
policy is consumer-owned after setup; subsequent setup/upgrade and repeated
`sc-lint init --just` must preserve its edits, consumer-owned recipes, all three analyzer
entries, and ordinary/default/full execution. This exception supplies missing
consumer policy; it does not copy maintainer manifests, clippy/rustfmt/deny,
custom rules or `just` modules.

Released 0.8.4 inventory schema uses
`boundaries/<owner_package>/<record>.toml`: boundary_id, owner_package,
owner_crate_path and name, with public.facade, implementation, composition,
dependencies, references, testing, enforcement and status tables. Active
records use `state = "concrete_landed"`. A nonempty public facade and
`boundaries/planning.toml` with `[planning].current_sprint = "A.1"` are
required even for a new consumer. The planning value is initial consumer
metadata, not a copy of this repository's sprint state.

Observed released archive:
`sc-lint_0.8.4_aarch64-apple-darwin.tar.gz`, SHA256
`798e245719cad2383650eb51dc7ccabd8eaa63e44c53733a4313a3a1cc69dbf2`.
A minimal consumer-shaped workspace with fresh generated inventory ran
`just lint`, `just lint default`, and `just lint full` successfully, each
reporting five steps. The bootstrap receipt, exact command argv and zero exit
status for sc-boundary/sc-portability/sc-runtime are required evidence; TOML
inspection alone cannot certify analyzer execution.

Historical 0.8.4 qualification: the released binary rejected subsequent
`sc-lint init --just` after adding the three declarations/profiles and
consumer `db-prepare`, with exit 3 and
`CLI.SC_LINT_INTEGRATION_CONFLICT`. Release source
`crates/sc-lint/src/consumer_integration.rs` classifies only canonical files
or version-only configuration drift as preservable; arbitrary config/Justfile
extensions. This is retained as Phase C historical evidence; it is no longer
the active behavior requirement. The sc-runtime#117 waiver is retired by the
released 0.8.6 qualification below. Consumer edits must never be removed or
analyzer execution suppressed to obtain a passing receipt.

The user-waiver probe was rerun successfully on the remaining criteria:
ordinary/default/full each reported five passing steps; the structured
`lint.ci.consumer` full-profile receipt identified the exact three analyzer
argv strings with status pass. Both subsequent init attempts returned the
recorded exit3, and config/Justfile/edited boundary policy stayed byte-exact.
This remains historical 0.8.4 profile/preservation evidence, not an init
success claim.

Released 0.8.6 repeat-init qualification: the published
`sc-lint_0.8.6_aarch64-apple-darwin.tar.gz` archive passed its published
SHA-256. In an isolated consumer using the actual SDK profiles from
`template/sc-lint.toml`, an `extra-db-prepare` recipe, and an edited external
boundary policy, two native `sc-lint init --just` runs exited 0. Both runs
reported the customized files as preserved, and SHA-256 snapshots of the
configuration, Justfile, and policy were unchanged.

### Related Documents

- [REQ-RUN-0307](requirements.md): sc-lint consumer install, its minimum version and its recipe names.
- [NFR-RUN-0006](requirements.md): the template carries no lint knowledge.
- [REQ-RUN-0004](requirements.md): this repository's own `just lint`, `just test` and
  `just new <dest>`.
- [REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md): boundary manifests for this repository's crates.
- [REQ-RUN-0401](requirements.md): `answers.schema.json` is the versioned contract sc-lint
  consumes.
- [ADR-RUN-0401](architecture.md): the generation pipeline. The consumer install
  is `sc-lint init --just`, owned by a-6, not a prototype handoff.
- [ADR-RUN-0029](#adr-run-0029-this-repositorys-own-crates-are-linted-by-the-standard-sc-lint-setup): former point 6, the standard sc-lint setup for this repository's own crates.

---

## ADR-RUN-0029: This repository's own crates are linted by the standard sc-lint setup

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  

### Context

Split from [ADR-RUN-0005](#adr-run-0005-lint-and-just-infrastructure-belong-to-sc-lint)
point 6 on 2026-12-20 so that record keeps the template's lint install. The
decision is made in this document; the sc-runtime design does not state it.

ADR-RUN-0005 gives every generated project its lint and `just` install from
sc-lint, the source of truth for both. This repository's own workspace crates
still need lint rules and a check of their inter-crate edges and public
facades. A hand-written lint and boundary policy for those crates would
duplicate what sc-lint owns and would not change when sc-lint's rules change.

### Decision

This repository's own crates MUST be linted by the standard sc-lint setup,
including `sc-lint-boundary`, through `just lint`. `sc-lint-boundary`
enforces inter-crate edges and each crate's public facade list only
([REQ-RUN-0005](requirements.md)). The single-crate command and its exit codes
are in the sprint a-1 evidence record.

### Rationale

The repository that ships the sc-lint consumer install uses the same setup
itself, so its crates follow the rules sc-lint owns and the boundary manifests
under `boundaries/<crate>/` ([REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md))
are checked on every lint run.

### Consequences

Positive: a change to sc-lint's rules reaches this repository through the
sc-lint version it pins, with no hand-written policy here to edit. Every
addition to a crate's exported items is a visible boundary-manifest change.

Negative: `sc-lint-boundary` checks inter-crate edges and the public facade
list only; it has no wrapper-type analysis, so the ban on public types that
wrap an Axum, rmcp or sqlx type ([ADR-RUN-0001](#adr-run-0001-framework-instantiates-project-wires-no-command-registry)
point 4) still needs `arch-qa` review.

### Alternatives Considered

- A hand-written lint and boundary policy (clippy, rustfmt and deny
  configuration and custom edge checks) for this repository's crates.
  Rejected because it duplicates what sc-lint owns and does not pick up a
  change to sc-lint's rules.

### Implementation

Enforced by: `req-qa` on [REQ-RUN-0005](requirements.md), and
[REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md) (the `just lint` run).

### Related Documents

- [ADR-RUN-0005](#adr-run-0005-lint-and-just-infrastructure-belong-to-sc-lint): the template's lint install; this record is its former point 6.
- [REQ-RUN-0005](requirements.md): the edge table the boundary manifests encode.
- [REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md): boundary manifests for this repository's crates.
- [REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md): `just lint` runs `sc-lint-boundary`.

---

## ADR-RUN-0006: Library errors are typed values; no public panics

**Status:** Active  
**Version:** 1.6.0
**Last Updated:** 2026-12-27
**Decision Date:** 2026-09-19  

### Context

Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it).

Amended 2026-12-27 (owner, phase-m, ANC-002):
every published sc-runtime crate declares its error codes once with
`sc_error::error_codes!` (crate `sc-error`, minimum version 0.2.0, no upper
bound, ANC-004); that generated enum is the crate's one error enum, replacing
its hand-written error type, and errors cross crate boundaries as
`sc_error::Error` through `?`, with no conversion code between crates. The
scope is every published sc-runtime crate (ANC-006). Point 1 is restated,
point 6 is added, the `sc-command` enum OPEN is closed, and the
no-public-panics decision (point 3) is unchanged.

Amended 2026-12-27 (phase-m, architect decisions D28 and D10): point 1
admits a crate that declares no `sc_error::error_codes!` invocation because
its errors are another crate's codes (`monty-invoke`,
`sc-runtime-db-sqlite`); such a crate returns `sc_error::Error`. Point 2 adds
`Envelope::into_result`, which returns `ErrorDocument`.

Amended 2026-12-27 (owner, phase-m, ANC-003): point 5 now sends an error
that crosses a process boundary as the sc-error/1 document in the envelope's
`error` value, in place of the `OpError` wire form, matching
[REQ-CMD-0002](sc-command/requirements.md).

2026-10-31 bounded amendment: [ADR-RUN-0017](#adr-run-0017-initial-release-observability-shim)
records the fixed-literal Noop invariant, foreign EventError signature and
application-only try_log unwind dispositions; all other panic/error rules below apply.

Source: sc-runtime design, 2026-09-19: stated by the owner for `sc-config` only. The `sc-error` decision of points 1 and 6: owner (Rand), 2026-12-27, phase-m anchors ANC-001, ANC-002, ANC-004 and ANC-006 (docs/plans/phase-m/anchors.json). Extending the rule to `sc-transport`, `sc-command` and `sc-runtime`, the one-enum-per-crate rule and the banned-construct list are decided in this document.

`sc-config` has a stated base requirement: every public method returns a
discriminated union (in Rust, `Result<T, ConfigError>` with a typed error
enum) and nothing panics. The same reasoning applies to all four crates: they
run inside long-lived daemons, where a panic is an outage, and inside CLIs
driven by agents, where a panic is a failure no caller can parse.

Each crate also carried its own hand-written error enum, so an error that
passed from one crate to another needed conversion code at every crate
boundary. `sc-error` exists to remove that code: a crate declares its codes
once with `sc_error::error_codes!`, and the generated enum converts into one
shared `sc_error::Error` through `?` (ANC-001). The forces are that callers
and agents must still branch on a stable code, that the conversion code must
go, and that sc-runtime must not wrap or re-export `sc-error` (ANC-005).

Two public signatures in `sc-command` are dictated by third-party libraries
and cannot name an sc-runtime error enum: an rmcp `#[tool]` function must
return `Result<CallToolResult, McpError>`, and axum's `IntoResponse`
conversion cannot fail.

### Decision

The owner of the error rule and of the panic rule is
[NFR-RUN-0009](requirements.md); this ADR records the decision behind it.

1. Every fallible public function in every sc-runtime library crate
   (the published crates `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`,
   `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`,
   `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`) MUST return
   `Result<T, E>`, where `E` is either the crate's one error enum, generated
   by its single `sc_error::error_codes!` invocation, or `sc_error::Error`.
   A crate whose errors are another crate's codes declares no
   `sc_error::error_codes!` invocation and returns `sc_error::Error` (D28).
   The generated enum replaces the crate's hand-written error type
   (`ConfigError` in `sc-config`, `TransportError` in `sc-transport`,
   `RuntimeError` in `sc-runtime`, and the like). The design states the typed
   rule for `sc-config`; for the other crates it is decided in this
   document, and the use of `sc-error` is the owner's decision (ANC-002).
2. Recorded exception: `sc_command::IntoMcp::into_mcp` returns
   `Result<CallToolResult, McpError>`, where `McpError` is rmcp's error type,
   the `sc-command` conversion of `Envelope<T>` into an axum response
   (`IntoResponse`) is infallible, and `sc_command::Envelope::into_result`
   returns `Result<T, Box<ErrorDocument>>`. The first two signatures are dictated
   by rmcp and axum; `into_result` returns `ErrorDocument` because a client
   cannot rebuild an `sc_error::Error` from a document, as sc-error 0.2.0 has
   no `Deserialize` (D10, D72, [NFR-CMD-0012](sc-command/requirements.md)). Point 1
   does not apply to them.
3. No public function in those crates may panic on caller input or on
   environment state. None of `unwrap`, `expect`, `panic!`, `unreachable!`,
   `todo!`, `unimplemented!`, panicking `[]` indexing may be reachable from a
   public function. There is no allowance for an exception justified by a
   code comment.
4. Public APIs MUST NOT return opaque errors such as `anyhow::Error` or
   `Box<dyn Error>`.
5. An error returned by a service function that crosses a process boundary
   MUST reach the client as the sc-error/1 document of its `sc_error::Error`
   (keys `schema`, `code`, `class`, `severity`, `message`, `details`, `hints`
   and `cause`) in the `error` value of the response envelope
   `{version, ok, data, error}`; `code` is a stable string such as
   `DAEMON.NOT_RUNNING`. It replaces the former `OpError` wire form with the
   fields `kind`, `code`, `message`, `details` and `suggested_action`. The
   document is defined by [REQ-CMD-0002](sc-command/requirements.md).
6. An error from another published sc-runtime crate MUST pass on as
   `sc_error::Error` through `?`. No crate contains a `From` implementation
   or a `map_err` between two sc-runtime crates' error types. Each crate
   depends on `sc-error` directly with a minimum version of 0.2.0 and no
   upper bound (ANC-004).

Closed 2026-12-27 (ANC-002): the former OPEN on whether `sc-command` needs an
error enum of its own. It declares its codes with `sc_error::error_codes!`
like every other crate; `into_mcp` stays covered by point 2.

Open question: whether a response the framework produces before or outside a
service function is an envelope is undecided: an axum response for an unknown
route, an axum rejection of a request body, an rmcp protocol error. The owner
of this question is [REQ-RUN-0203](requirements.md). Point 5 makes no claim about those
responses.

### Rationale

A panic in a long-lived daemon is an outage, and a panic in an agent-driven
CLI is a failure no caller can parse, so public functions return typed errors
and never panic. One shared `sc_error::Error`, built from codes each crate
declares once, lets an error pass from crate to crate through `?` without the
conversion code that one hand-written enum per crate required (ANC-001,
ANC-002), while the stable code keeps the error branchable.

### Consequences

Callers can branch on error variants. The generated `daemon/src/main.rs`
returns `ExitCode` and turns config and runtime errors into exit codes and
messages. `sc-config`, `sc-transport` and `sc-runtime` each carry a small
error enum and a test per variant.

Positive (2026-12-27): an error passes from one crate to the next through `?`
with no conversion code, and every crate's error carries a stable code that
callers and agents branch on. Negative (2026-12-27): every crate gains a
dependency on `sc-error`, whose release cadence sc-runtime does not control;
replacing each hand-written enum is a breaking change to every crate's public
API; and a caller that matched a crate's variants must match the generated
enum or the code instead.

### Alternatives Considered

- Keep one hand-written error enum per crate with `From` conversions between
  crates (the pre-2026-12-27 decision). Rejected because every crate boundary
  needs conversion code, which `sc-error` exists to remove (ANC-001).
- Wrap or re-export `sc-error` from an sc-runtime crate. Rejected because the
  owner chose a direct dependency with no wrapper (ANC-005).
- `anyhow`-style opaque errors in public APIs. Rejected because callers and
  agents cannot branch on them.
- Constructors that panic on bad input. Rejected because config loads at the
  top of `main` before logging exists, where a panic is the least diagnosable
  failure.
- Wrapping rmcp's `McpError` in an `sc-command` enum returned by `into_mcp`.
  Rejected because an rmcp `#[tool]` function must itself return
  `Result<CallToolResult, McpError>`, so every tool would have to convert
  back.

### Implementation

Enforced by: `req-qa` on [NFR-RUN-0009](requirements.md), which owns the rule and its
criteria; the per-crate NFRs listed below, which reference it and add only
crate-specific strictness; `rust-best-practices-agent` review for the banned
constructs of point 3 reachable from public functions.

### Related Documents

- [NFR-RUN-0009](requirements.md): owner of the error rule and the panic rule, including the
  `into_mcp` exception.
- [NFR-CFG-0001](sc-config/requirements.md): every fallible `sc-config` function returns
  `Result<T, ConfigError>` or `Result<T, sc_error::Error>`.
- [NFR-CFG-0007](sc-config/requirements.md): no public `sc-config` function panics.
- [NFR-TRN-0004](sc-transport/requirements.md): `sc-transport` errors are `TransportError`
  values.
- [NFR-CMD-0003](sc-command/requirements.md): no public `sc-command` function panics; the
  `into_mcp` signature.
- [NFR-RT-0004](sc-runtime/requirements.md): `sc-runtime` errors are `RuntimeError` values.
- [REQ-CMD-0002](sc-command/requirements.md): the sc-error/1 document in the envelope's `error` value (formerly the `OpError` keys).
- [REQ-RUN-0203](requirements.md): every surface responds with the envelope
  `{version, ok, data, error}`; owns the framework-generated-response
  question.

---

## ADR-RUN-0007: Async end to end on Tokio; `sc-config` is synchronous

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: "everything is async end to end: handler, service function, sqlx pool" stated by the owner and carried unchanged from the earlier SC scaffold decisions; the synchronous `sc-config` follows from the design's dependency list for that crate. Point 4 (library crates, and what is outside the request path) is decided in this document; not stated by the sc-runtime design  

### Context

A daemon built with these crates serves REST requests and MCP tool calls on
one Tokio runtime, and reaches SQL through an `sqlx::Pool`, which is an async
API. A Tokio worker thread serves many requests, so one blocking call in a
handler or a service function stalls every other request scheduled on that
worker. `sc-config`, in contrast, is called once at the top of `main`, before
any request exists, and must stay usable by programs that have no async
runtime.

### Decision

The `0.1.1` types-only injection contract uses object-safe `CanonicalLog`
behind `SharedCanonicalLog`. Legacy library constructors install fixed
`sc-runtime` or `sc-cron` Noops; injected Arc identity survives builder phases,
shared scheduler handles, workers and component propagation. Canonical events
are emitted directly and rejection cannot replace application, HTTP, store,
process or scheduler outcomes. No library owns logger flush or shutdown.
The planned initial release uses the command-owned contract and private
application adapter over registry 1.5.0 under ADR-RUN-0017. Queue-full and
disconnected native errors pass through unchanged; the adapter-local unwind
boundary maps poison panic to a fixed EventError. Internal locks may contend;
there is no wait-free or universal no-panic claim. Legacy fixed-literal Noop
validation has the explicit invariant exception in ADR-RUN-0017. Upstream
capability/direct Arc proof and removal of the temporary contract/edge follow
in a separate cleanup task, not an initial unpublished-1.5.1 prerequisite.

1. The generated daemon MUST run on the Tokio runtime
   (`#[tokio::main] async fn main`).
2. Every step on the path of a request MUST be an `async fn`: the REST
   handler (`crates/daemon/src/routes.rs`), the MCP tool
   (`crates/daemon/src/mcp.rs`), the service function (`crates/service`), and
   the store query function, which awaits an `sqlx::Pool`.
3. Code on a request path MUST NOT block a Tokio runtime thread. The list of
   banned calls is owned by [NFR-RUN-0002](requirements.md).
4. Decided in this document; not stated by the sc-runtime design: points 2
   and 3 also apply to the server-side code of `sc-runtime` and
   `sc-transport` (serving requests, graceful shutdown) and to
   `sc_transport::Client`, whose request methods MUST be `async fn`.
   Bind-time and shutdown-time file operations in those crates (taking the
   `daemon.lock` lock, replacing a stale socket file when binding, removing
   the socket file on shutdown) are outside the request path and are not
   covered by point 3.
5. `sc-config` is the deliberate exception. Its public API MUST be
   synchronous, and it MUST NOT depend on `tokio`. Its `load` is called once
   at start-up and is not on a request path.

### Consequences

Latency under load is not hostage to one slow blocking call. Every service
function can be called from a REST handler and an MCP tool alike without a
bridge. A CLI that only needs configuration does not link an async runtime
for it. Reload, change notification and async interop for configuration, if
built later, go into a separate crate that depends on `sc-config`.

### Alternatives Considered

- Synchronous service functions run through `tokio::task::spawn_blocking`.
  Rejected because `sqlx::Pool` is already async, so this would add a bridge
  at every call for no gain.
- An async `sc-config` for uniformity. Rejected because it would bring
  `tokio` into every program that reads configuration once at start-up,
  including small CLIs.

### Implementation

**Enforced by:** the inspection and grep criteria of
[NFR-RUN-0002](requirements.md) over `crates/*/src` and `template`, including its
criterion for the request paths of `crates/sc-transport` and
`crates/sc-runtime`; the `tokio` entry in the forbidden edges of the
`sc-config` boundary manifest ([REQ-RUN-0005](requirements.md)), checked by
`sc-lint-boundary` through `just lint`; the `async fn` and `.await` grep of
[NFR-CFG-0003](sc-config/requirements.md).

### Related Documents

- [NFR-RUN-0002](requirements.md): owner of the async rule, the banned blocking calls and
  their criteria.
- [ADR-CFG-0003](sc-config/architecture.md): `sc-config` is synchronous and has two
  dependencies.
- [NFR-CFG-0003](sc-config/requirements.md): `sc-config` has a synchronous API in v0.1.
- [REQ-TRN-0004](sc-transport/requirements.md): socket-file operations at bind time, which
  are outside the request path.
- [REQ-RT-0005](sc-runtime/requirements.md): graceful shutdown, whose file operations are
  outside the request path.

---

## ADR-RUN-0008: Requirements must mean less code; prefer standard designs

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: stated by the owner as the design's third principle ("standardise below the application layer, with general code, not extra requirements") and as "prefer standard designs over hand-rolled pieces"  

### Context

The purpose of `sc-runtime` is to stop projects hand-assembling the same
stack (Tokio, Axum, an MCP server, a clap CLI, sqlx stores) differently each
time. A framework that grows its own requirements, adapters and tooling moves
that work into the framework and makes every project learn it. Build, test,
reporting and runtime are the same in every project; projects legitimately
differ only at the application layer. This ADR governs what may enter the
requirements files, the architecture files and the sprint plans.

### Decision

1. A requirement or a crate boundary MUST be admitted only if it results in
   less code to write across the projects that use `sc-runtime`.
2. A requirement that can only be met by custom code or an adapter, where a
   standard tool or crate already does the job, MUST be rejected or rewritten
   to use that tool.
3. `sc-runtime` standardises build, test, reporting and runtime. It MUST NOT
   add requirements at the application layer.
4. Every building block of the four library crates and of the template MUST
   be a standard, widely used crate, used the way its own documentation
   shows. The list of chosen crates and the list of prohibited constructs
   (registry, macro system, code generator, portable query layer, wrapper
   type) are owned by [NFR-RUN-0003](requirements.md).
5. Points 1 to 3 apply to these documents themselves: every new or changed
   requirement, ADR and sprint deliverable is tested against them.

### Consequences

Several things a framework might be expected to have are deliberately absent:
a command registry, surface-snapshot tooling, a render engine, a logging
facade. The SQLite write actor is `sc-runtime-db-sqlite`, added by
[ADR-RUN-0012](architecture.md). Amended 2026-10-25. A reviewer may reject an
addition solely because it fails point 1.

### Alternatives Considered

- A framework with its own abstractions over Axum, rmcp and sqlx. Rejected
  because every abstraction is code this repository maintains and every
  project must learn, where the libraries are already documented.
- Adopting an existing scaffold (loco-rs, rust-web-app,
  axum-postgres-template). Rejected because none has the split between a
  daemon and a thin HTTP client; they remain pattern references.

### Implementation

**Enforced by:** [NFR-RUN-0004](requirements.md), by review of each sprint plan and of each
new or changed requirement (the reviewer states what code the requirement
saves a project from writing); [NFR-RUN-0003](requirements.md), by its `proc-macro` and
`macro_rules!` greps and by `arch-qa` review of each crate's public API.

### Related Documents

- [NFR-RUN-0004](requirements.md): requirements must mean less code; the review criteria.
- [NFR-RUN-0003](requirements.md): standard crates used the documented way; the prohibited
  constructs.
- [ADR-RUN-0001](architecture.md): no command registry, macro system or wrapper type.
- [ADR-RUN-0005](architecture.md): lint and `just` infrastructure are left to sc-lint.

---

## ADR-RUN-0009: Daemon-process tests run in a virtual machine; no test daemon

**Status:** Active  
**Decision Date:** 2026-09-20  
**Source:** decided by the owner on 2026-09-20, from experience in another SC project; not stated in the sc-runtime design  

### Context

Integration tests want to run the daemon. A developer's machine usually has
the application's real daemon running, so a test that starts a daemon there
either collides with it or must be made different from it. In another SC
project this produced thousands of daemons left running by tests, and the
daemon's singleton requirements and gates had to be strengthened to stop
them. The obvious way out is a test daemon: a crate or executable that is
mostly the daemon but safe to start in tests. It drifts from the production
daemon and increases the code to maintain, and tests against it stop proving
anything about the code that ships.

### Decision

The instance root is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)). colima is a Linux
virtual-machine runtime for macOS.

1. The escape path for a test that is not safe on a developer's host is a
   virtual machine (colima is the named example) or an ephemeral CI runner.
   It is never a test variant of the daemon.
2. There MUST NOT be a test daemon: no crate, binary, cargo feature or build
   configuration that reproduces the daemon for tests, and no test-only
   switch in production daemon code. `sc_runtime::testing::DaemonFixture`,
   its crate-private shutdown trigger (which starts the same shutdown
   sequence a signal starts, [ADR-RT-0004](sc-runtime/architecture.md)) and a
   cargo feature that only gates the `testing` module are not a test daemon
   and not a test-only switch: they change no behaviour of `run()` and select
   no alternative code path. What is forbidden is code that makes the daemon
   behave differently under test.
3. A test that starts a daemon as a separate process, uses the default
   instance root, or involves the service manager MUST run only on an
   isolated machine and MUST NOT run on a developer's host. Any future
   auto-start tests introduced with deferred ADR-RUN-0204 inherit this rule.
4. A test that runs the daemon in-process through
   `sc_runtime::testing::DaemonFixture` on a temporary instance root MAY run
   on a developer's host, provided every resource the fixture daemon opens
   (lock, endpoint, database files) is under that temporary instance root.
   This is decided in this document as an interpretation of the owner's
   decision, which the owner has not yet confirmed;
   [ADR-RT-0004](sc-runtime/architecture.md) makes that fixture the real
   builder path, not a separate implementation. Where the endpoint does not
   derive from the instance root (the Windows TCP default, OPEN in
   [ADR-RT-0004](sc-runtime/architecture.md)), fixture tests are
   daemon-process tests under point 3 until that is decided.
   A host-run test MUST NOT execute the CLI binary; every test that does is
   a process test under point 3. In Phase A, CLI behavior is proven on the
   host through an in-process path and by an isolated real-binary smoke. This
   safety rule does not prescribe the deferred ADR-RUN-0304 helper shape.
5. The `daemon.lock` singleton MUST NOT be weakened for tests.
6. Building or provisioning a virtual machine is not part of v0.1. Phase A
   records the rule in this repository; generated-project wording is deferred
   with REQ-RUN-0311.

**OPEN:** beyond Phase B's fixed generated SIGINT/SIGTERM job, how other
daemon-process tests are selected and detect an isolated machine remains
undecided; [NFR-RUN-0010](requirements.md) owns the question. The Phase B job
requires its dedicated marker plus GitHub Actions' hosted-runner values and
fails closed before spawn. The launchd comparison belongs to deferred
ADR-RUN-0204.

### Consequences

Production daemon code has one shape, and tests exercise it. Nothing a developer runs on the host can start, collide with or leak a
daemon process: host-run tests use the in-process fixture and the host-safe
CLI path. The tests that need a real
daemon process, the real singleton and the real service manager execute where
a leaked or colliding daemon costs nothing, whichever command starts them;
whether `just test` starts them inside a virtual machine is a question for
the standard SC `just` system. Until a virtual machine is set up for a project, those tests run only in CI.
Any future launchd comparison needs macOS, which a Linux virtual machine
cannot give.

### Alternatives Considered

- A test daemon crate or executable, mostly like the daemon. Rejected: it
  drifts from the production daemon, doubles the maintenance, and its tests
  do not prove production behaviour. This is the alternative the decision
  exists to rule out.
- Run daemon-process tests on the developer's host with a separate instance
  root for every test. Rejected as the general answer: it depends on every
  test, including future ones, getting the isolation right, and a test that
  gets it wrong collides with or leaks beside the developer's real daemon.
  It remains correct for the in-process fixture, which cannot leak a process.
- Build and ship a virtual machine definition as part of v0.1. Rejected by
  the owner for the MVP; the rule is delivered as guidance.

### Implementation

**Enforced by:** the success criteria of [NFR-RUN-0010](requirements.md)
(no test-daemon crate, binary, feature or `cfg`; no daemon-process test
executes on a developer's host, and they run in CI); `arch-qa` review of any
new crate, binary or feature whose purpose is testing the daemon.

### Related Documents

- [NFR-RUN-0010](requirements.md): the rule for this repository and its open questions
- [REQ-RUN-0311](requirements.md): deferred generated-project guidance
- [NFR-RUN-0005](requirements.md): isolated, parallel tests on temporary instance roots
- [REQ-RUN-0206](requirements.md): deferred CLI auto-start, whose future tests inherit this rule
- [REQ-RT-0002](sc-runtime/requirements.md): the `daemon.lock` singleton
- [ADR-RT-0004](sc-runtime/architecture.md): the fixture is the real daemon

---

## ADR-RUN-0010: Two AppName newtypes; no runtime name

**Status:** Active  
**Version:** 1.1.0
**Last Updated:** 2026-12-27
**Decision Date:** 2026-10-24  

### Related Documents

Source: sprint a-1, recorded before a-2, a-3, or a-5 freezes a facade. ADR-RUN-0006 stays the typed-error rule and does not carry this decision. Amended 2026-12-27 (phase-m records pass 4, decision D13): `sc_config::AppName` rejects with `CONFIG.INVALID_NAME`; only `sc_transport::AppName` keeps `APP.INVALID_NAME`.

- [ADR-RUN-0006](architecture.md): typed library errors. Unchanged by this ADR.
- `tests/fixtures/app-name-vectors.json`: the only accept and reject enumeration.

### Context

Configuration and the client wire each need a validated application name.
`sc-runtime` already depends on `sc-transport`, so a third newtype inside
`sc-runtime` would duplicate the predicate and add a fallible conversion that
is not a boundary. The forces are: each crate keeps its own typed error
(ADR-RUN-0006), the two identities must accept exactly the same strings, and
no crate should gain a dependency only to share one name type.

### Decision

1. There are two crate-local types and no shared `AppName` type and no fifth
   crate. `sc_config::AppName` is the configuration identity.
   `sc_transport::AppName` is the client wire identity (`resolve_endpoint`,
   `instance_root`) and the name `Daemon::builder` borrows.
2. `Client::new` takes an `Endpoint` only. `Daemon::builder` takes
   `&sc_transport::AppName`.
3. There is no `sc_runtime::AppName`. `sc-runtime` does not re-export the
   transport type under another name and does not convert inside `run`.
4. Both constructors use one predicate: ASCII `A-Z`, `a-z`, `0-9`, `-`, `_`,
   length 1 through 64 bytes. Rejection uses that crate's own error code:
   `sc_config::AppName` rejects with `CONFIG.INVALID_NAME`, and
   `sc_transport::AppName` rejects with `APP.INVALID_NAME` (amended
   2026-12-27, phase-m decision D13). Display is `as_str` or `AsRef<str>`.
   There is no `Deref`.
5. The only enumeration of accept and reject strings is
   `tests/fixtures/app-name-vectors.json`. This ADR does not paste those
   strings. The file is not packaged in any crate. Generation tooling uses
   the project-name `pattern` on `wizard/answers.schema.json` and does not
   re-implement the predicate. a-2, a-3, and a-6 tests load the file. a-5
   does not construct a runtime name.

### Rationale

Each identity stays in the crate that owns its boundary, so neither crate
depends on the other and each keeps its own error enum (ADR-RUN-0006). One
predicate and one vector file keep the two types accepting the same strings.
A distinct code per crate (decision D13) tells a caller which boundary
rejected the name; `APP.INVALID_NAME` stays with `sc-transport`, which owns the
wire identity.

### Consequences

**Positive:**

- No fifth crate and no shared dependency only for a name type.
- `sc-runtime` has no fallible name conversion inside `run`.
- One vector file proves both types accept the same strings.

**Negative:**

- The predicate is implemented twice, once per crate, and only the shared vector file keeps the two in step.
- A program using both crates constructs two name values from one string.
- a-2 does not freeze `sc_config::AppName` until this ADR is Active. a-3 uses `sc_transport::AppName` for `resolve_endpoint`, `instance_root`, and `Daemon::builder`.

### Alternatives Considered

#### Alternative 1: A third `sc_runtime::AppName`

**Description:**

A third `sc_runtime::AppName`, with a fallible conversion from the transport type inside `run`.

**Pros:**

- `sc-runtime` names its own type.

**Cons:**

- Duplicates the predicate and adds a conversion that is not a boundary.

**Why Rejected:**

`sc-runtime` already depends on `sc-transport`; the duplicate predicate is not a boundary.

#### Alternative 2: One shared `AppName` in a fifth crate

**Description:**

Put one `AppName` type in a new crate that `sc-config` and `sc-transport` both depend on.

**Pros:**

- One implementation of the predicate.

**Cons:**

- Adds a fifth crate and a shared edge between two crates that must stay independent.

**Why Rejected:**

The two identities stay crate-local.

### Implementation

**Key Components:**

- a-2, a-3, and a-6 tests that load `tests/fixtures/app-name-vectors.json` and do not embed a second list.
- `arch-qa` review that `sc-runtime` has no `AppName` type and does not convert inside `run`.

---


## ADR-RUN-0201: Daemon owns the database; all clients use HTTP

**Status:** Active  
**Version:** 1.1.0
**Last Updated:** 2026-12-27
**Decision Date:** 2026-09-19  

### Context

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003): the daemon-not-running
error is an `sc_error::Error` with the code `DAEMON.NOT_RUNNING`, and
`run <app> daemon start` is one of its hints, in place of `suggested_action`.

Source: sc-runtime design, 2026-09-19: stated by the owner and carried
unchanged from the earlier SC scaffold decisions. The non-zero exit in point
5 is decided in this document. Carries SC scaffold ADR-014 (daemon always
running).

A generated project has a daemon process and a CLI. A CLI that opens the
database itself when no daemon is running is convenient, but it creates a
second writer to a SQLite file (SQLite allows one writer at a time), a second
code path to SQL, and behaviour that differs depending on whether a daemon
happens to be up.

### Decision

1. The daemon MUST be the only process that opens the local database.
2. The daemon MUST hold a hard singleton: an OS exclusive lock, taken with
   `std::fs::File::try_lock` by `sc-runtime`, on the file `<instance-root>/daemon.lock`,
   held for the life of the process.
3. Every client (the project's own CLI, a frontend, an MCP client) MUST reach
   the daemon over HTTP. The listener is a Unix domain socket at
   `<instance-root>/daemon.sock` by default on macOS and Linux, and TCP on
   `127.0.0.1` by default on Windows.
4. The CLI MUST NOT have a direct-database mode and MUST NOT link sqlx.
5. When the daemon is unreachable, the CLI MUST report the typed error with
   code `DAEMON.NOT_RUNNING` whose hints include `run <app> daemon start`,
   and
   MUST exit non-zero (the non-zero exit is decided in this document).
6. Report-only commands MUST NOT start the daemon. An explicit `daemon start`
   subcommand that execs the daemon binary is allowed. That subcommand is
   not auto-start. Deferred [ADR-RUN-0204](architecture.md) stays the optional
   auto-start layer and is not a Phase A closure.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)).

v0.1 of `sc_runtime::Daemon::builder()` binds exactly one listener.
`TransportConfig` is `#[non_exhaustive]` and has no `additional_endpoints`
field. `sc-transport` can bind either a UDS or a TCP listener
([REQ-TRN-0003](sc-transport/requirements.md),
[REQ-RT-0001](sc-runtime/requirements.md)).

### Rationale

- One writer and one code path to SQL keep the local store consistent, and a typed `DAEMON.NOT_RUNNING` error with a hint tells a person or an agent how to recover.

### Consequences

Positive: there is one code path to SQL and one writer of the local store.

Negative: every CLI command needs a running daemon, so a command run while no
daemon is up fails until the user runs `daemon start`; the error for its
absence is typed and carries a hint that a person or an agent can follow.

The owner-directed Phase A recut keeps the CLI report-only. Deferred
[ADR-RUN-0204](architecture.md) preserves the previously proposed auto-start
design as history and future input.

The singleton governs the local store only. A shared Postgres store, when
`store-postgres` arrives after v0.1, may be written by daemons on several
hosts.

### Alternatives Considered

- A direct-database fallback in the CLI when no daemon is running. Rejected
  because it adds a second SQLite writer and a second code path to SQL.
- A PID file as the singleton mechanism. Rejected because it goes stale after
  a crash and races between two starting daemons.
- Probing the port or socket as the singleton mechanism. Rejected because it
  races: two daemons can both probe before either binds.

### Implementation

Enforced by: [NFR-RUN-0001](requirements.md) (for the generated `cli` crate,
`cargo tree -p cli -e normal --prefix none` prints no line beginning with
`sqlx `, so the CLI cannot open a database); the tests of
[REQ-RUN-0202](requirements.md): a unit test of the CLI's rendering of
`DaemonNotRunning`, and an isolated-machine run of the report-only CLI with
no daemon, each asserting the code `DAEMON.NOT_RUNNING`,
the `run <app> daemon start` hint and a non-zero exit; the two-daemon
test in [REQ-RT-0002](sc-runtime/requirements.md).

### Related Documents

- [REQ-RUN-0202](requirements.md): the CLI has no fallback and returns `DAEMON.NOT_RUNNING`.
- [REQ-RT-0002](sc-runtime/requirements.md): the OS lock on `daemon.lock`; a second daemon fails
  before opening a store.
- [REQ-TRN-0002](sc-transport/requirements.md): how `sc-transport` resolves the instance
  root.
- [REQ-TRN-0006](sc-transport/requirements.md): `sc-transport` maps a connection failure to
  `TransportError::DaemonNotRunning`.
- [ADR-TRN-0005](sc-transport/architecture.md): transport access control (socket-file
  permissions on UDS; TCP listeners unauthenticated in v0.1 and loopback by
  default).

---

## ADR-RUN-0202: One Axum router carries REST, OpenAPI and MCP

**Status:** Active  
**Version:** 1.2.0
**Last Updated:** 2026-12-27
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19: MCP inside the daemon over HTTP, same binary and same port, stated by the owner; rmcp over `mcpkit-axum`, stateless mode, `utoipa` with `utoipa-axum`, and the rmcp minor pin are design recommendations accepted for sprint planning. The two facts the design marks as unverified are held separately in ADR-RUN-0203. The manifest grep in Enforced by is decided in this document. Former points 5 and 6 (the rmcp minor pin and the excluded libraries) moved to [ADR-RUN-0030](#adr-run-0030-rmcp-is-pinned-to-a-minor-version-and-mcpkit-axum-and-aide-are-not-used) on 2026-12-20. Amended 2026-12-27 (phase-m pass 2): a reserved-route conflict is reported as an `sc_error::Error` whose `RuntimeError::of` value is `RouteConflict`.

A REST API with an OpenAPI document and an MCP server are usually separate
processes or separate ports. In an sc-runtime daemon they must be one binary
on one port, reaching the same service functions. The libraries involved
(`axum`, `utoipa-axum`, `rmcp`) are developed independently, and rmcp shipped
five versions in the 30 days before 2026-09-15.

This ADR holds the shape, which is accepted. Whether particular library
versions coexist, and whether one struct can carry both schema derives, are
unverified facts held in [ADR-RUN-0203](architecture.md).

### Decision

1. REST routes, the `openapi.json` document and the MCP service MUST be
   carried by one `axum::Router`, served unchanged on every listener `run()`
   binds, so REST and MCP share a listener and a port.
   ("Served unchanged" is superseded by [ADR-RT-0006](sc-runtime/staging/ADR-RT-0006/architecture.md)
   and [ADR-RT-0008](sc-runtime/staging/ADR-RT-0008/architecture.md).)
2. REST routes and the `openapi.json` document MUST come from a
   `utoipa_axum::OpenApiRouter` populated with the `routes!` macro, so one
   registration yields both the router and the spec.
3. MCP tools MUST be defined with rmcp `#[tool]` and `#[tool_router]`.

   Points 2 and 3 except `sc-command`'s `Ops::add`, `Built` and `Surfaces`
   ([ADR-RUN-0001](#adr-run-0001-framework-instantiates-project-wires-no-command-registry)
   point 4; decision run-phase-j.178, which settles run-phase-j.216):
   `Ops::add` adds a route to a `utoipa_axum::OpenApiRouter` with its
   `routes` method and a tool to an rmcp `ToolRouter` with `add_route`,
   without the `routes!` macro or `#[tool]`.
4. The MCP tools MUST be served by rmcp's `StreamableHttpService` in stateless
   mode, mounted with `nest_service("/mcp", ...)` on that router.
5. Moved to [ADR-RUN-0030](#adr-run-0030-rmcp-is-pinned-to-a-minor-version-and-mcpkit-axum-and-aide-are-not-used).
6. Moved to [ADR-RUN-0030](#adr-run-0030-rmcp-is-pinned-to-a-minor-version-and-mcpkit-axum-and-aide-are-not-used).
7. If an unverified fact of [ADR-RUN-0203](architecture.md) turns out false, the
   library versions change, or the way the input struct is declared changes.
   Points 1 to 6 do not change.

The OpenAPI document route is `GET /openapi.json`. The health route is
`GET /health`, status 200, body the `sc_command` success envelope with data
`{ "status": "ok" }`. Those paths are reserved: a project router that already
defines them, or `/mcp` when `.mcp(...)` was called, makes `run()` return
an `sc_error::Error` whose `RuntimeError::of` value is `RouteConflict` (code
`RUNTIME.ROUTE_CONFLICT`) instead of panicking in axum.

### Rationale

One router on one listener lets REST and MCP share a port and reach the same
service functions in one binary, and one `OpenApiRouter` registration yields
both the route and its entry in the OpenAPI document, so the two cannot
disagree.

### Consequences

Stateless mode means the template carries no MCP session store, and
`sc-runtime` adds no session state of its own. MCP clients that only speak
stdio are out of scope for v0.1.

Other Active ADRs and requirements may depend on this shape: the builder
takes an ordinary `OpenApiRouter` and an ordinary rmcp service
([ADR-RUN-0001](architecture.md)), and `sc-command` converts an envelope into
an rmcp `CallToolResult`.

The cost: because one router carries all three, the `axum`, `utoipa-axum`
and `rmcp` versions must coexist ([ADR-RUN-0203](architecture.md)), and a
breaking bump of any one of them fails the fixture matrix until the daemon is
updated. MCP clients that only speak stdio cannot connect to the daemon.

### Alternatives Considered

- A separate MCP process or port. Rejected because MCP is required to be part
  of the daemon: same binary, same port, same service functions.
- A stateful MCP session mode. Rejected because it would put a session store
  into the template.

### Implementation

Enforced by: the fixture matrix ([REQ-RUN-0701](requirements.md)), which generates a
project per answers fixture and runs `just lint` and `just test` in it, so a
breaking rmcp, utoipa-axum or axum bump fails CI; the example test and the
stateless-mode criterion of [REQ-RUN-0302](requirements.md) (a `tools/call` sent with no
prior `initialize` and no session header succeeds); the one-listener test of
[REQ-RUN-0205](requirements.md). Former points 5 and 6 are enforced as
[ADR-RUN-0030](#adr-run-0030-rmcp-is-pinned-to-a-minor-version-and-mcpkit-axum-and-aide-are-not-used) states.

### Related Documents

- [ADR-RUN-0203](architecture.md): the two unverified facts and the version pins.
- [REQ-RUN-0205](requirements.md): project routes, `openapi.json`, a health route and `/mcp`
  on one listener.
- [REQ-RUN-0302](requirements.md): the template's MCP service is stateless and the template
  has no session store.
- [REQ-RT-0004](sc-runtime/requirements.md): what `sc-runtime` mounts on the router; it adds
  no session state.
- [NFR-RUN-0007](requirements.md): rmcp is pinned to a minor version in every manifest.
- [ADR-RUN-0030](#adr-run-0030-rmcp-is-pinned-to-a-minor-version-and-mcpkit-axum-and-aide-are-not-used): former points 5 and 6, the rmcp minor pin and the excluded libraries.
- [ADR-RUN-0001](#adr-run-0001-framework-instantiates-project-wires-no-command-registry): point 4 and the `Ops::add` exception to points 2 and 3.

---


## ADR-RUN-0030: rmcp is pinned to a minor version, and `mcpkit-axum` and `aide` are not used

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  

### Context

Source: sc-runtime design, 2026-09-19: rmcp over `mcpkit-axum`, `utoipa` with
`utoipa-axum`, and the rmcp minor pin are design recommendations accepted for
sprint planning. The manifest grep in Implementation is decided in this
document. Split from [ADR-RUN-0202](#adr-run-0202-one-axum-router-carries-rest-openapi-and-mcp)
points 5 and 6 on 2026-12-20, so that record keeps the router shape.

The daemon's router depends on `axum`, `utoipa-axum` and `rmcp`, which are
developed independently. `rmcp` shipped five versions in the 30 days before
2026-09-15: a generated project with an open-ended requirement would pick up
a new minor version on its first build and could break on a day nobody
changed anything. Other libraries offer the same MCP and OpenAPI jobs.

### Decision

1. Every manifest that names rmcp MUST pin it to a minor version.
2. `mcpkit-axum` and `aide` MUST NOT be used.

### Rationale

A pin turns every rmcp upgrade into a reviewed change that CI has tested.
One library per job keeps the router built from `rmcp` and `utoipa-axum`,
whose documentation describes the project's code.

### Consequences

Positive: a new rmcp minor version cannot break a generated project until a
reviewed change moves the pin, and only one MCP library and one OpenAPI
library appear in the dependency graph.

Negative: every rmcp minor upgrade, including one with a needed fix, waits for
a manifest change in this repository and in each generated project.

### Alternatives Considered

- `mcpkit-axum` as the MCP server library. Evaluated and rejected in favour of
  `rmcp`, the official Rust MCP SDK, which provides Streamable HTTP as a Tower
  service.
- `aide` for OpenAPI generation. Rejected in favour of `utoipa` with
  `utoipa-axum`, whose `OpenApiRouter` yields the router and the spec from one
  registration.

### Implementation

Enforced by: for point 1, the grep of [NFR-RUN-0007](requirements.md); for
point 2, `grep -rnE 'mcpkit|aide' --include=Cargo.toml crates template` prints
nothing.

### Related Documents

- [ADR-RUN-0202](#adr-run-0202-one-axum-router-carries-rest-openapi-and-mcp): the router shape; this record is its former points 5 and 6.
- [NFR-RUN-0007](requirements.md): rmcp is pinned to a minor version in every manifest.
- [ADR-RUN-0203](architecture.md): the version pins.

---

## ADR-RUN-0203: Library versions on one router; one struct for both schemas

Phase C planned amendment, owned by c-1: the optional standard-cron DTO is
defined once in sc-cron-commands, and api-types/projections import that owned
type. Its independent optional schema feature implements JsonSchema/ToSchema
on the same request/response family using the existing probe's frozen schemars
and Utoipa identities. Adapter/schema also selects command/schema: the canonical
Envelope<T> owner supplies schema traits matching their custom
wire serialization, with no wire changes, copied wrapper models or orphan
implementations. C-1 commits compileable declarations and schema manifest/
boundary baseline before c-3/c-6; c-3 enables schema on selected daemon/service
edges and compiles real Parameters<CronRequest>/typed Utoipa projections against
the executor double. C-6 preserves the contract; c-4 verifies actual tools/list
and OpenAPI schema consistency. CLI/default graphs remain schema/server-free
through this adapter edge. This extends the one-struct decision's ownership
for the shared library type; it does not authorize duplicate DTOs or generic
schemas in place of the typed library-native projections. Amended 2026-12-27
(owner, phase-m, ANC-003): `OpError` and `ErrorKind` are removed; the
envelope's `error` is the sc-error/1 document.

**Status:** Active  
**Version:** 1.2.0
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19: both facts are marked by the design as unverified and to be confirmed by the spike before anything relies on them. Split out of ADR-RUN-0202 and ADR-RUN-0302 so that those two hold only accepted decisions  
Acceptance: made Active, or amended, by sprint a-1  
Amended: 2026-12-20 by the owner (Rand, run-phase-j.116): the frozen matrix's rmcp entry moves from 3.8/3.9 to the 3.13 series

#### Phase C frozen runtime matrix (queried 2026-11-04)

This matrix supersedes the historical a-1 pins below for Phase C. Official
crates.io sparse index records were queried at
`https://index.crates.io/rm/cp/rmcp`, `https://index.crates.io/ut/oi/utoipa`, and
`https://index.crates.io/ut/oi/utoipa-axum`. Latest non-yanked released versions
were **rmcp 3.8.0**, **utoipa 6.0.0**, and **utoipa-axum 0.3.0**. Freeze
schemars **1.2.3**, the resolved identity satisfying RMCP's JsonSchema bound.
C-3 consumes this exact matrix; newer versions require an ADR amendment and
repeat qualification, not an implicit latest upgrade.

> Update 2026-11-22: advisory fixes moved rmcp to 3.9.0 (RUSTSEC-2026-0462)
> and rusqlite to 0.43 / libsqlite3-sys 0.40 (RUSTSEC-2026-0459). Both remain
> inside the ranges that sqlx 0.9.1 sqlite and schemars 1.2.3 accept.

> Update 2026-12-20 (Rand, run-phase-j.116): the matrix's rmcp entry is the
> 3.13 series (`~3.13` in sc-runtime, sc-command and the template daemon),
> replacing 3.8.0 and 3.9.0, because the MCP Apps helpers need it.

The temporary composition manifest compiles ordinary OpenApiRouter split and
Axum nest_service of the streamable-HTTP service, real Parameters<CronRequest>,
schema_for!(CronRequest), Envelope<CronResponse> JSON/OpenAPI schemas, and the
same sc-command nominal logging trait with command-dependent cron. Locked
`cargo metadata --format-version 1 --all-features` is traversed from each
runtime/daemon composition root via resolve.nodes[].deps[].pkg. Identify each
reachable package by `(name, version, source)`, not display text or dependency
key aliases; require exactly one tuple for each selected rmcp/utoipa/
utoipa-axum/schemars identity, and require locked RMCP/Utoipa equal the dated
latest registry selections. The composition probe passed on this matrix.
C-3 repeats this algorithm for the actual migrated runtime and generated
daemon graphs; this probe does not claim their later migration is complete.

Shared release versions: sc-config, sc-transport, sc-command, sc-runtime,
sc-cron and sc-cron-commands are all **0.2.0** in the Phase C release. Every
public crate participates in each release. The internal sc-runtime-db-sqlite
helper remains publish=false. Command publishes before cron/runtime and cron
before cron-commands; every declared normal prerequisite is registry-visible
before its dependent. Preserve cron's defaults-off temporary command edge and
nominal logging trait (ADR-RUN-0017), without server activation or an upstream
cleanup claim.

C-3 owns the atomic normal manifest/version/lock/template migration; C1's
additive declarations retain the current checkout's baseline packages until
that handoff. C-4 alone qualifies existing-kit all-crates publication and owns
its authorized release/visibility/no-patch registry-consumer proof. This
matrix is not publication approval. The historical mixed-version selective
probe failed, but no selective-publishing feature is required by the corrected
all-public-crates contract.


### Context

[ADR-RUN-0202](architecture.md) fixes the shape: one `axum::Router` carries
REST routes from `utoipa-axum`, the `openapi.json` document and an rmcp
`StreamableHttpService` at `/mcp`. [ADR-RUN-0302](architecture.md) fixes that
an operation's request struct is defined once, in the generated project's
`api-types` crate. Two facts that this combination relies on have not been
verified by anyone: that the intended library versions resolve to one `axum`
version, and that one struct can carry both the schema derive rmcp reads
(`schemars::JsonSchema`) and the one utoipa reads (`utoipa::ToSchema`).
The problem decided here is which library versions the router uses and which
derives every `api-types` request struct carries, while both facts are
unproven and a wrong guess is rework in four crates and every struct.

### Decision

1. Library versions: `axum` 0.8, `utoipa-axum` 0.2 and `rmcp` 3.x are used
   together on one router, with exactly one `axum` version in the dependency
   graph.
2. Each request struct in `api-types` derives `Serialize`, `Deserialize`,
   `schemars::JsonSchema` and `utoipa::ToSchema`, for example
   `pub struct CreateWidget { pub name: String }`. That one struct is the rmcp
   `Parameters<T>` input of the MCP tool and the request body of the REST
   handler.

Both points are verified by sprint a-1. The evidence rows are defined in
[REQ-RUN-0102](requirements.md). The right-hand column below is a non-normative
summary of those rows:

| # | Fact | Evidence row in REQ-RUN-0102 |
|---|---|---|
| 1 | `rmcp` 3.x, `utoipa-axum` 0.2 and `axum` 0.8 coexist on one `axum::Router` with no dependency version conflict | V1: `cargo tree -i axum` for the spike shows one `axum` version, and the spike serves a REST route and `/mcp` from one router |
| 2 | rmcp `Parameters<T>` accepts a struct that also derives `utoipa::ToSchema`, with no clash between the two derives or their schemas | V2: the struct compiles and answers as a REST body and as `Parameters<T>`; MCP `tools/list` returns an input schema for the tool and `openapi.json` contains the struct as a component schema |

The right-hand column summarises the rows; the rows in
[REQ-RUN-0102](requirements.md) are the definition of "proven".

### Consequences

Sprint a-1 proved both rows. V1 is true: `cargo tree -p spike-server -i axum`
prints one version, `axum v0.8.9`, and one process served REST, OpenAPI, and
`/mcp`. V2 is true: `Note` derives `Serialize`, `Deserialize`,
`schemars::JsonSchema`, and `utoipa::ToSchema`, and both the REST body and
`Parameters<Note>` answered. MCP `tools/list` returned an `inputSchema` for
`note_put`. `openapi.json` lists component schema `Note`.

Pins from that run: `axum` 0.8.9, `utoipa` 5.5.0, `utoipa-axum` 0.2.0, `rmcp`
3.7.0 (`~3.7`), `sqlx` 0.9.0, `reqwest` 0.13.5. The full command log is the
sprint a-1 evidence record at the end of this file.

Point 1 holds on those pins. `utoipa-axum` 0.2.0 resolves `utoipa` 5.5.0, not
utoipa 6. Point 2 holds for one struct with both derives. The MCP `tools/list`
dump question is closed without investigation.

**Positive:**

- One `api-types` struct is both the MCP tool input and the REST request body,
  so the two surfaces share one schema source.

**Negative:**

- The pins are frozen: a newer version of any of the four crates requires an
  ADR amendment and repeat qualification, as the move to the rmcp 3.13 series
  did.

### Rationale

Both facts fix the dependency versions of four crates and the derive list of
every `api-types` struct, so they are proven by sprint a-1 before anything
relies on them; a wrong guess would be rework everywhere. One struct carrying
both derives avoids duplicate request structs that drift
([ADR-RUN-0302](architecture.md)).


### Alternatives Considered

- Treating the two facts as true and planning on them. Rejected because they
  fix the dependency versions of four crates and the derive list of every
  `api-types` struct, so a wrong guess is rework everywhere.
- Separate request structs per surface from the start, avoiding fact 2.
  Rejected as the default because duplicate structs drift
  ([ADR-RUN-0302](architecture.md)); it remains the fallback if row 2 is
  false.

### Implementation

Enforced by: before acceptance, the spike `examples/spike` built in sprint
a-1, which produces the evidence of rows V1 and V2 of
[REQ-RUN-0102](requirements.md). After acceptance, because the spike is deleted before
`v0.1.0`: the fixture matrix ([REQ-RUN-0701](requirements.md)) and the example test of
[REQ-RUN-0302](requirements.md), in which MCP `tools/list` returns the example tools and
`openapi.json` lists the example paths, built from the same `api-types`
structs.

### Related Documents

- [REQ-RUN-0101](requirements.md): what `examples/spike` contains and which three clients
  must reach one service function.
- [REQ-RUN-0102](requirements.md): owner of the evidence rows V1 and V2 and of the version
  record. Sprint a-1 moved this ADR from Proposed to Active.
- [ADR-RUN-0202](architecture.md): the accepted shape these facts sit under.
- [ADR-RUN-0302](architecture.md): one shared `api-types` struct; no generated client.
- [NFR-RUN-0007](requirements.md): rmcp is pinned to a minor version in every manifest.

---

## ADR-RUN-0204: The CLI auto-starts the daemon, launched as launchd would

**Status:** Deferred — post-core application layer
**Decision Date:** 2026-09-20  
**Source:** decided by the owner on 2026-09-20. The sc-runtime design, 2026-09-19, records report-only as the default and lists auto-start as undecided; this ADR replaces that default  
**Amends:** [ADR-RUN-0201](architecture.md) point 6 (the CLI never starts the daemon)  

**Disposition Date:** 2026-09-21
**Disposition:** The owner-directed Phase A recut restores report-only as the
minimal core/template behavior and defers auto-start to a later optional
application layer. The decision text below remains design history and future
input; it does not amend ADR-RUN-0201 for Phase A and is not a Phase A closure
gate.

### Context

Every CLI command needs a running daemon
([ADR-RUN-0201](architecture.md)). Under report-only behaviour a person or an
agent has to start the daemon by hand before the first command works.
Starting it from the CLI removes that step, and experience with auto-start
in other SC projects shows its cost: a daemon started as a child of the CLI
inherits the caller's environment. Variables from a shell, an agent session
or a CI job leak into a long-lived process, so the daemon's behaviour depends
on who happened to run the first command, and the difference lasts until the
daemon restarts.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)).

### Decision

1. The generated CLI MUST auto-start the daemon by default when it finds the
   daemon is not running, wait for it to accept a connection, and then run
   the requested command.
2. The CLI-started daemon MUST be started the same way it starts when
   launchd (the macOS service manager) launches it cleanly from its service
   definition: the same program, the environment, working directory, standard
   streams and session of a launchd launch, and the service definition's
   arguments plus only the explicit values of point 4. That exception is
   decided in this document; the alternative without it is the first OPEN
   below. The daemon's startup directory MUST always be the same directory,
   whoever starts it and from wherever, and never the CLI's current
   directory (decided by the owner on 2026-09-20); which directory is OPEN in
   [REQ-RUN-0206](requirements.md).
3. The daemon MUST NOT inherit the CLI's environment. Environment leakage is
   the named risk of this decision and MUST be prevented by construction and
   proven by test, not left to convention.
4. Values the daemon needs from the CLI's invocation (a resolved endpoint or
   instance root) MUST be passed explicitly, never through inherited
   environment.
5. The `daemon.lock` singleton resolves concurrent auto-starts; exactly one
   daemon survives and every CLI connects to it.
6. `DAEMON.NOT_RUNNING` remains the result when auto-start is disabled or
   the started daemon does not become reachable. The CLI still has no
   direct-database mode.

Points 1 and 3 to 6 are binding now, and so is the startup-directory rule of
point 2 on every platform; only which directory it is remains OPEN. That
choice also decides which configuration the daemon reads, because
`sc_config::load` reads `config` relative to the working directory. The
equality clause of point 2 is
conditional on the service-definition and launch-mechanism OPENs of
[REQ-RUN-0206](requirements.md), and binds on macOS once they are decided.
The sprint that implements auto-start MUST decide them first and amend this
ADR and [REQ-RUN-0301](requirements.md) (the rendered layout) in the same
change. Until then the binding floor on every platform is point 3 together
with: the daemon inherits no working directory, terminal, standard streams or
session from the CLI.

**OPEN:** what auto-start does when the CLI's resolved endpoint or instance
root is not the default is undecided: pass the values explicitly (the
exception in point 2), or auto-start only for the default endpoint and report
`DAEMON.NOT_RUNNING` when an override is in effect.  
**OPEN:** the carrier for the explicit values of point 4 (daemon command-line
arguments, or a configuration value and where it is stored) is undecided.  
**OPEN:** the launch mechanism is undecided: ask launchd to start the
registered job, or spawn directly with a constructed clean launch. A job
started from its registered definition takes no per-invocation values, so
that mechanism cannot satisfy point 4 on its own.  
**OPEN:** the Linux and Windows equivalents, whether the template ships the
service definitions, how auto-start is disabled, and the wait bound are
undecided.  
**OPEN:** which crate holds the auto-start code is undecided. The generated
`cli` crate conflicts with nothing but cannot be upgraded after generation;
`sc-transport` requires narrowing its crate-wide ban on process spawning
([REQ-TRN-0006](sc-transport/requirements.md)); a new library crate requires
amending the four-crate rule ([REQ-RUN-0001](requirements.md),
[ADR-RUN-0002](architecture.md), [ADR-RUN-0003](architecture.md)).

[REQ-RUN-0206](requirements.md) owns the behaviour and these questions.

### Consequences

A first command works with no set-up. The daemon a CLI starts is
indistinguishable from the one the service manager starts, so a fault can be
reproduced by restarting the service. The project needs a service definition
to measure "the same way" against, and the CLI needs a way to hand the daemon
its endpoint and instance root without the environment. Tests must prove the
absence of leaked variables from outside the daemon process. The singleton
lock that already exists makes concurrent auto-start safe without new
coordination code.

### Alternatives Considered

- Report-only, the design's recorded default: the CLI prints
  `DAEMON.NOT_RUNNING` and the user starts the daemon. Rejected by the owner
  as the default because every first command fails; it remains the behaviour
  when auto-start is disabled or fails.
- Auto-start by spawning the daemon as an ordinary child process of the CLI.
  Rejected because the child inherits the caller's environment, working
  directory and terminal, which is exactly the leak this decision exists to
  prevent.
- Auto-start with a filtered copy of the CLI's environment (an allow-list or
  deny-list of variables). Rejected because the result still depends on the
  caller, and a list of variables is never complete; the requirement is
  equality with the launchd launch, not a cleaned-up caller environment.

### Implementation

**Enforced by:** the success criteria of [REQ-RUN-0206](requirements.md), in
particular the sentinel-variable test that reads the started daemon's
environment from outside the process and the macOS comparison with a
launchd-started daemon; `arch-qa` review of the auto-start code for any
process spawn that inherits the caller's environment.

### Related Documents

- [REQ-RUN-0206](requirements.md): owns the auto-start behaviour and its open questions
- [REQ-RUN-0202](requirements.md): `DAEMON.NOT_RUNNING` when auto-start is disabled or fails
- [REQ-RUN-0310](requirements.md): `--endpoint` and `SC_ENDPOINT` in the generated binaries
- [REQ-RT-0002](sc-runtime/requirements.md): the `daemon.lock` singleton
- [NFR-RUN-0005](requirements.md): tests never use the developer's real instance root
- [ADR-RUN-0201](architecture.md): amended by this ADR

---

## ADR-RUN-0307: write_rows upserts one row identity

**Status:** Active  
**Version:** 1.1.0
**Created:** 2026-10-27
**Last Updated:** 2026-12-27
**Owner:** Rand Lee
**Decision Date:** 2026-10-27  

Source: arch-qa ARCH-002, 2026-10-27. The upsert contract is recorded here so the earlier sentence stays intact.
Amends: this record amends the `write_rows` sentence of [ADR-RUN-0301](architecture.md) point 2.
Amended: 2026-12-27 (phase-m P6, architect decision D55): `StoreError` declares the classes `NOT_FOUND`, `CONFLICT` and `UNAVAILABLE`; its colliding rows are renamed `RowNotFound`, `StoreConflict` and `StoreUnavailable`, with wire codes unchanged. 2026-12-27 (phase-m P6, architect decision D59): version 1.0.0 adds the Raptor header fields, the Rationale and Alternatives sections, and moves the Amends line into the body; the decision points are unchanged. 2026-12-27 (decision D90): point 2 names `StoreError` (declared with `sc_error::error_codes!`) in place of `StoreCode`.

### Context

[ADR-RUN-0301](architecture.md) point 2 says `write_rows` replaces the named
table: it clears the rows, then inserts the batch, so a second copy does not
return `StoreConflict`. The generated stores upsert one row identity and do not
clear the table. The problem is that the Active record and the generated stores
disagree about what a write does to rows already in the table. Two forces apply:
the record must describe the stores as they behave, and an Active ADR sentence is
not rewritten in place, because a later ADR names the decision it amends.

### Decision

1. `write_rows` upserts one row identity and does not clear the table.
   Distinct identities accumulate, so `abc` and `ABC` both remain. A second
   write of the same identity replaces that row and does not return
   `StoreConflict`.
2. This decision amends the `write_rows` sentence of
   [ADR-RUN-0301](architecture.md) point 2. The rest of that point stays as
   written, including optional `EngineStore`, `StoreTarget`, `StoreError` (declared with
   `sc_error::error_codes!`), and
   `TableName`.

### Rationale

The upsert contract is the contract the generated stores already follow, so
recording it makes the ADR match the code instead of the code matching a
sentence nobody implemented. An upsert keeps the property point 2 wanted from
the replace: writing the same rows a second time succeeds and does not return
`StoreConflict`. Recording it in a new ADR keeps the earlier sentence of
ADR-RUN-0301 intact, as an ADR change requires.

### Consequences

**Positive:**

- A second write of the same identity replaces that row and does not return
  `StoreConflict`, so repeating a copy is safe.
- The template stores follow this contract. They do not clear the table
  before the write, so the record and the code agree.

**Negative:**

- Distinct identities stay in the destination table: a row absent from the
  batch is not removed, and `abc` and `ABC` both remain as separate rows.
- A reader of ADR-RUN-0301 point 2 must also read this record to learn the
  current `write_rows` contract.

### Alternatives Considered

#### Alternative 1: Keep the replace contract of ADR-RUN-0301 point 2

**Description:**

`write_rows` clears the named table, then inserts the batch.

**Why Rejected:**

The generated stores upsert one row identity and do not clear the table, so
the record would not describe the stores.

#### Alternative 2: Rewrite the Active sentence of ADR-RUN-0301 point 2

**Description:**

Write the upsert contract into the `write_rows` sentence of point 2 itself.

**Why Rejected:**

Writing that contract into the Active sentence of point 2 is not how an ADR
changes. A later ADR names the decision it amends.

### Related Documents

- [ADR-RUN-0301](architecture.md) point 2, the `write_rows` sentence this decision amends.

---

## ADR-RUN-0305: SQLite and Postgres meet in a generated consumer adaptor

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-10-25
**Last Updated:** 2026-12-25
**Owner:** Rand Lee
**Decision Date:** 2026-10-25

Source: Owner, 2026-10-25. The storage plan is a generated adaptor in the consumer repository.
Amends: [ADR-RUN-0301](architecture.md) points 4 and 6.
Amended: 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn): point 12 gains the `[lib]` name `<project>_<role>` and the role dependency key; point 13 names `<project>-api-types`. Version 1.1.0 adds the Raptor header fields and the Rationale section; the other decision points are unchanged.

### Context

SC projects pair a local SQLite database with a remote Postgres or SQL database. The local database is a cache. A cache moves rows between the two stores. The first phase-b writeup put that pairing behind one `StorageBackend` and one constructor that accepted both `sqlite://` and `postgres://`. A query written for both engines is forbidden by [ADR-RUN-0301](architecture.md) point 4. That writeup was deleted. The pairing itself is the plan.

The problem is where rows cross between the two engines. The forces: each engine must keep its own SQL; the two stores hold the same schema or a similar one, with tables or columns on only one side; the copy and host-aggregate patterns recur across SC projects; and the sc-runtime library crates must not own any one consumer's rollup or schedule.

### Decision

1. SQLite and the layout's one sqlx engine meet in an adaptor crate generated into the consumer repository. That engine is Postgres or MySQL. Amended 2026-10-25.
2. The copy adaptor is a local SQLite database with the remote schema, for faster or offline access.
3. The host-aggregate adaptor is one SQLite database for this host and a Postgres database that aggregates many hosts. The same shape uses MySQL when MySQL is the layout's one sqlx engine. The consumer repository defines the rollup. Amended 2026-10-25.
4. `just new` (`scripts/new_project.py`) generates the adaptor and its models. The library crate `sc-runtime` does not.
5. Generation flags name tables and columns that exist on only one of the two stores. Skipping a table is allowed in either direction.
6. Every consumer repository gets the same generated implementation of a common pattern. Each engine's SQL is in that engine's store crate.
7. An adaptor that is neither the copy pattern nor the host-aggregate pattern is written by the consumer from the store building blocks.
8. The consuming application schedules synchronization. The adaptor starts no timer.
9. The consumer adaptor moves rows between the stores. The sc-runtime crates do not.
10. Two stores in one application use the same schema or a similar schema.
11. Two stores in one application use one shared trait or a different trait per store.
12. A generated package name is the project name, a hyphen, and its role. Its `[lib]` name is the project name, an underscore, and its role, with every hyphen turned into an underscore (for example `trus_schema`). Its workspace dependency key stays the role (`schema = { package = "trus-schema", ... }`), so `use schema::` works inside the workspace; the crate's own binaries, tests, examples and doctests use the `[lib]` name.
13. Row type structs are in `<project>-schema`. `<project>-api-types` is for non-database types. The adaptor depends on `<project>-schema`.
14. `RowRecord.payload` is UTF-8 JSON whose keys are column names. Amended 2026-10-25.

### Rationale

The owner set the storage plan as a generated adaptor in the consumer repository (Source, 2026-10-25). A query written for both engines is forbidden by [ADR-RUN-0301](architecture.md) point 4, so each engine keeps its own SQL in its store crate and the adaptor only moves rows between them. Generating the common copy and host-aggregate patterns gives every consumer the same implementation instead of each inventing its own. Project-prefixed package and `[lib]` names let generated crates be published to crates.io without collisions between projects ([REQ-RUN-0384](staging/REQ-RUN-0384/requirements.md)); keeping the role as the workspace dependency key keeps `use schema::` paths short inside the workspace (owner-backed ruling, issue #533).

### Consequences

[REQ-RUN-0313](requirements.md) through [REQ-RUN-0330](requirements.md) are this decision. Phase b plans them with the writer, the lint profile, and sc-cron: eight sprints, `b-1` through `b-8`. The adaptor is rendered for a layout that has SQLite and a SQL engine. The rusqlite writer sprint does not replace the template sqlx store.

Positive: every consumer repository gets the same generated implementation of the copy and host-aggregate patterns, and the library crates stay free of row movement and scheduling (points 6, 8 and 9). Negative: the adaptor code lives in each consumer repository rather than in a shared crate, the consumer must schedule synchronization itself, and an adaptor outside the two patterns is written by hand from the store building blocks (point 7).

### Alternatives Considered

- One SQL string executed on both SQLite and Postgres. Rejected. Each engine has its own SQL. A shared trait, or a different trait per engine, is allowed. The schemas are the same or similar.
- Leaving the pairing for each consumer to invent. Rejected. A common pattern has one generated implementation.

### Related Documents

- [ADR-RUN-0301](architecture.md) points 4 and 6.
- [REQ-RUN-0313](requirements.md) through [REQ-RUN-0330](requirements.md).

---

## ADR-RUN-0302: One shared `api-types` struct; no generated Rust client

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: design recommendations accepted for sprint planning; the allowance for differing edge shapes was stated by the owner. The clause that one struct carries both schema derives and is the rmcp `Parameters<T>` input is unverified and is held in ADR-RUN-0203  

### Context

An earlier proposal generated the CLI's HTTP client with `progenitor` from
the daemon's OpenAPI document. `progenitor` reads OpenAPI 3.0.x and `utoipa`
5 emits OpenAPI 3.1.0, so that chain does not connect. Separately, REST and
MCP could each define their own request structs for the same operation, which
invites the two to drift apart.

### Decision

1. The template's example operation MUST define each request and response
   struct once, in the generated `api-types` crate, for example
   `pub struct CreateWidget { pub name: String }`.
2. The REST handler, the MCP tool and the CLI command MUST all use that one
   struct; the `daemon` and `cli` crates both depend on `api-types`.
3. The template MUST NOT define the same logical struct twice.
4. There MUST NOT be a generated Rust client; `progenitor` is not used.
5. A project MAY give MCP and REST different JSON shapes at the edge, provided
   both convert to the same service-function input before anything reaches
   SQL. Nothing in the four library crates enforces either choice.

Which derives the struct carries, and that it is the rmcp `Parameters<T>`
input, is not decided here: it rests on an unverified fact and is held in
[ADR-RUN-0203](architecture.md). If that fact proves false,
[ADR-RUN-0203](architecture.md) requires points 2 and 3 of this ADR to be
amended in the same change.

### Consequences

Daemon and CLI compile against the same structs, which gives the type safety
a generated client would give, without a generator. One struct for every
surface satisfies the sc-ai-cli convention that a CLI's JSON is not reshaped
between surfaces. Frontends still generate a TypeScript client from the
daemon's `openapi.json` with whichever generator they prefer.

### Alternatives Considered

- `progenitor` generating the CLI client from `openapi.json`. Rejected because
  it reads OpenAPI 3.0.x only and `utoipa` 5 emits 3.1.0.
- Separate request structs per surface in the template example. Rejected
  because the example is what projects copy, and duplicate structs drift.

### Implementation

**Enforced by:** `arch-qa` review of `template/` for points 1 to 4; the
example test of [REQ-RUN-0302](requirements.md), run for every fixture by the fixture
matrix ([REQ-RUN-0701](requirements.md)), in which the generated daemon's `openapi.json`
lists the example paths and MCP `tools/list` returns the example tools, both
built from the one `api-types` struct; for point 4, inspection of the rendered
`Cargo.toml` files for `progenitor`.

### Related Documents

- [REQ-RUN-0201](requirements.md): an operation is one pair of `api-types` structs and one
  service function.
- [REQ-RUN-0301](requirements.md): the generated workspace layout, including `api-types`.
- [REQ-RUN-0302](requirements.md): the `widget.create` and `widget.get` example on all
  three surfaces.
- [ADR-RUN-0203](architecture.md): the unverified fact that one struct can carry both
  schema derives and be the `Parameters<T>` input.

---

## ADR-RUN-0303: Crate graph of the generated workspace

**Status:** Active  
**Version:** 1.0.0
**Created:** 2026-09-19
**Last Updated:** 2026-12-27
**Owner:** Rand Lee
**Decision Date:** 2026-09-19  
Amended: 2026-10-25 by [ADR-RUN-0305](architecture.md), [REQ-RUN-0329](requirements.md), and [REQ-RUN-0330](requirements.md); 2026-12-19 by the owner's decision "new desktop crate adr approved" (plan phase-j P8, P10 and section 2: the `desktop` crate and the bridge parity test); 2026-12-23 in phase-l (architect ruling R13: the `sc-script` edges of `service` and `daemon` under `script_endpoints`, and the `pyext` crate under `python_wheel`; point 2 aligned with ADR-RUN-0026 for the `store-sqlite` migrations edge); 2026-12-23 by the owner's ruling (pyr): the `daemon` row's conditional `sc-script` edge moved into its "MUST depend on" cell, matching the `service` row; the `service` row gains `sc-config` and `sc-observability-types` under `script_endpoints` (phase-l R17, REQ-SCR-0004); the edge owners named as REQ-RUN-0354 and REQ-RUN-0355 instead of REQ-RUN-0301 (owner ruling, pyr); 2026-12-24 in phase-l (architect rulings pyr, plan gate run-phase-l.48 and task run-phase-l.66: the Python connection is a second path to SQL; the template wires it read-only only; `pyext`, `python_wheel` and maturin deferred); 2026-12-27 (phase-m P6, architect decision D59: version 1.0.0 replaces 0.13.0 because Raptor rejects two-digit version parts; content unchanged)
Source: sc-runtime design, 2026-09-19: the generated-project crate table is a design recommendation accepted for sprint planning. The edges to `sc-command`, the edge `daemon` -> `api-types` and the location of `Stores` are not in that table; they follow necessarily from the design's own code for a service function, a REST handler and an MCP tool, as stated in each point  

The crate names in this ADR are the roles, which are also the workspace dependency keys. The published package name is the project name, a hyphen, and the role; the `[lib]` name is `<project>_<role>` with hyphens turned into underscores ([ADR-RUN-0305](architecture.md) point 12). `<project>-schema` holds the table description and the row structs. `<project>-api-types` holds non-database types. Amended 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn). The adaptor depends on `<project>-schema` and on the store crates whose rows it moves. `service` depends on the adaptor. `daemon` and `cli` do not.

### Context

A project rendered from `template/` is a Cargo workspace of small crates:
`api-types`, one `store-*` crate per database backend, `service`, `daemon` and
`cli`, plus `desktop` when the project is generated with `ui = web-desktop` and `pyext`
when it is generated with `python_wheel = true` (deferred, not in phase l).
The problem is which crate may depend on which, so that each binary links
only what it needs. The boundaries exist for mechanical reasons. sqlx needs one crate per
database for its compile-time query checks. The CLI must not link the daemon's
dependencies (axum, rmcp, sqlx), which forces `cli` and `daemon` apart and
puts the structs they share into `api-types`. The `desktop` binary must run the
same application as the daemon without wiring it a second time and without
linking `sc-runtime`. `service` is separate so that
REST and MCP have exactly one place to call. Script endpoints are ordinary
operations: a `service` function runs the script, and the `daemon` registers
the endpoint, so both need the crate that defines script endpoints, `sc-script`
(ADR-RUN-0034). sc-script defines no config or log API; the template passes
the app's own config and logger to scripts as ordinary app objects, so
`service` also needs `sc-config` and `sc-observability-types` (amended
2026-12-24, owner recut 3 addendum).

The design's crate table omits edges that its own code needs. A service
function returns `Result<Widget, sc_error::Error>` and declares its codes
with `sc-error` directly (amended 2026-12-27, phase-m, ANC-002, ANC-005). Every generated crate that defines an error type or has a fallible public function depends on `sc-error` directly, and a crate with neither does not (amended 2026-12-27, architect ruling pyr under ANC-005, [REQ-RUN-0713](requirements.md)): `api-types`, `schema`, each `store-*`, the adaptor, `service`, `daemon` and `cli`; not `desktop`. The `cli` crate also depends on `sc-error-cli`, which maps a failure to the exit code and renders to stderr only an error outside an operation (an argument error or an error before an operation is chosen); an operation failure under `--json` is the response envelope on stdout (amended 2026-12-27, ANC-010, [REQ-RUN-0709](requirements.md); amended 2026-12-27, phase-m P6, architect decision D58, following D29 and D39). A `daemon` handler returns `Envelope<T>`, calls `into_mcp()`
(both from `sc-command`, the second only with its `server` cargo feature) and
names `api-types` structs.

### Decision

The owners of these edges and of their criteria are
[REQ-RUN-0354](requirements.md) (required edges) and
[REQ-RUN-0355](requirements.md) (forbidden edges); this ADR records the decision behind them.

1. Required edges:

   | Crate | MUST depend on | Source of the edge |
   |---|---|---|
   | `api-types` | `serde`, `schemars`, `utoipa`, `sc-error` | design table; `sc-error` because it defines error types (ANC-005, REQ-RUN-0713) |
   | `schema` (only with a store) | `sc-error` | it defines error types (ANC-005, REQ-RUN-0713) |
   | `store-*` | `store-sqlite`: `sc-runtime-db-sqlite`, `sc-storage`, and `sqlx` for its migrations ([ADR-RUN-0026](architecture.md)); `store-postgres` and `store-mysql`: `sc-runtime-db-sqlx` with that engine's feature, `sc-storage`, and `sqlx` with exactly one driver feature; each also `sc-error` | [ADR-RUN-0301](architecture.md) point 1, amended 2026-12-07; `sc-error` for its fallible public functions (ANC-005, REQ-RUN-0713) |
   | `service` | the adaptor, `api-types`; `sc-error`; `sc-script`, `sc-command` with default features, `sc-config` and `sc-observability-types` when `script_endpoints` is true | design table; `sc-error` follows from service functions returning `sc_error::Error` (ANC-005); `sc-script` from the service function that runs a script (phase-l R5, R13); `sc-command` because script code names `sc_command::observability::SharedCanonicalLog` (decision D38); `sc-config` and `sc-observability-types` because the template passes the app's config and logger to scripts as app objects (owner recut 3 addendum, 2026-12-24) |
   | adaptor | `<project>-schema`, the `store-*` crates whose rows it moves, and `sc-error` | [ADR-RUN-0305](architecture.md), [REQ-RUN-0324](requirements.md); `sc-error` for its fallible public functions (ANC-005, REQ-RUN-0713) |
   | `daemon` | `service`, `sc-runtime`, `sc-config`, `sc-transport`, `sc-observability`, and `sc-observability-types`; `api-types`; direct `sc-command` with its `server` cargo feature; optional `sc-cron` behind generated feature `cron`; `sc-script` when `script_endpoints` is true; `sc-error` | design table and composition-root contract; `sc-error` for its error type and fallible public functions (ANC-005, REQ-RUN-0713); handler/configuration types require the direct command/transport/types edges; the embedding application owns optional cron; `sc-script` because the daemon registers the script endpoints (phase-l R5, R13) |
   | `cli` | `api-types`, `sc-transport`, `sc-command`, `sc-config`, none with the `server` cargo feature; `sc-error`; `sc-error-cli` | design table; `sc-error` for its error types (ANC-005, REQ-RUN-0713); `sc-error-cli` because the CLI maps a failure to its exit code, and an error outside an operation to stderr, through it (ANC-010, D58, [REQ-RUN-0709](requirements.md)) |
   | `desktop` (only with `ui = web-desktop`) | the `daemon` library (`daemon::endpoint`, `daemon::start`), `sc-runtime-desktop`, `tauri`, and `tauri-build` as a build dependency | plan phase-j P8, P10 and section 2.3 |
   | `pyext` (only with `python_wheel = true`; deferred) | `pyo3` | the consumer wheel crate that Python script endpoints import (phase-l ANC-010, R13; [REQ-RUN-0386](requirements.md)). Deferred 2026-12-24 (phase l embeds Python; the pyo3 wheel option returns in a later phase, sprint wh deferred) |

2. Only `store-*` crates depend on sqlx: `store-postgres` and `store-mysql` for queries (amended 2026-12-07), and `store-sqlite` for its schema migrations only, as [ADR-RUN-0026](architecture.md) decides (amended 2026-12-23). Only `service` and the adaptor depend on `store-*` crates. `service` depends on the adaptor. `daemon` and `cli` do not. Amended 2026-10-25.
3. The project's `Stores` struct MUST be defined in `service`. Request handlers take `&Stores`. The adaptor holds the store handles it uses to move rows. Amended 2026-10-25: the adaptor, as well as `service`, may depend on `store-*`.
4. `api-types` MUST NOT depend on any other crate of the generated workspace
   or on any framework crate from this repository.
5. `cli` MUST NOT have a normal (non-dev) dependency, direct or transitive,
   on `service`, `daemon`, any `store-*` crate, `sc-runtime`, `sqlx`, `axum`
   or `rmcp`. The rule and its scope are owned by
   [NFR-RUN-0001](requirements.md).
6. `store-*` crates MUST NOT depend on `service`, `daemon` or `cli`.
7. Only `daemon` may have a normal (non-dev) dependency on `sc-runtime`. A
   dev-dependency for the example test is covered by the OPEN in
   [REQ-RUN-0302](requirements.md) on which crate hosts that test.
8. Generated feature `cron` enables the optional daemon dependency on
   `sc-cron`; generated feature `monty` implies `cron` and enables
   `sc-cron/monty`. Feature-off generated builds do not link `sc-cron`.
   `sc-cron` remains independent of the generated workspace and never loads
   application configuration.
9. `desktop` MUST NOT depend on `sc-config`, `sc-transport` or `sc-runtime`,
   including as a dev-dependency: the endpoint comes from `daemon::endpoint`
   and the cancellation token is created inside `sc-runtime-desktop`'s
   `Bridge`. The bridge parity test lives in the generated `daemon` crate,
   which takes `sc-runtime-desktop` as a dev-dependency under
   `ui = web-desktop`. `desktop` is the only allowed normal dependent of
   `sc-runtime-desktop`; the `daemon` library's allowed dependents are the `daemon` and
   `desktop` binaries.

### Rationale

When `script_endpoints` is true, `service` takes `sc-command` as a direct
dependency, because its script code names
`sc_command::observability::SharedCanonicalLog`; by point 7 it may not depend
on `sc-runtime`, so a re-export cannot reach it. Without script endpoints
`service` uses no `sc-command` item other than `OpError`, which
`sc_error::Error` replaces, so it has no `sc-command` edge (amended
2026-12-27, phase-m decision D38). The generated daemon
also takes `sc-command` directly with `server`; `sc-runtime` does not re-export
it. The daemon crate defines `AppConfig` and owns full-observability/optional
cron composition. The CLI loads its own client configuration and does not
depend on the daemon crate for that type.

Amended 2026-12-24 (architect ruling pyr, plan gate run-phase-l.48): the single-code-path-to-SQL consequence is softened, because a Python script opens its own SQLite driver connection (ADR-RUN-0034 point 7); `pyext`, `python_wheel` and maturin are deferred, not in phase l.

### Consequences

`cargo build -p cli` links none of axum, rmcp or sqlx
([NFR-RUN-0001](requirements.md)). The Rust operations reach SQL through `service`; a Python script endpoint also opens its own SQLite driver connection, a second path to SQL (ADR-RUN-0034 point 7).
Because `Stores` lives in `service`, `daemon` names `service::Stores` in its
stores closure, its routes and its MCP tools without depending on a store
crate or on sqlx.

`desktop` and the `daemon` binary share one application assembly,
`daemon::start`, so config, logging, stores, routes, MCP and cron are wired
once. `desktop` links no `sc-runtime` edge of its own. The cost: the `daemon`
crate's tests build `sc-runtime-desktop` and, through it, `tauri`, under
`ui = web-desktop`.

With `script_endpoints = true`, scripts run from `service`, which holds the
script runners and supplies a Python script's connection; the Python
connection is a second path to SQL, opened by the script's own driver. The
template's example opens it read-only only (`file:<db>?mode=ro`), so the
template keeps one writer of the local store (ADR-RUN-0201); a read-write
connection is an application choice the template documents. The cost:
`service` and `daemon` then build `sc-script` and, through it, `monty-invoke`,
and `service` also builds `sc-config` and `sc-observability-types`.
With `python_wheel = true` (deferred, not in phase l), the `pyext` crate would add `pyo3` and a maturin build
to the project.

### Alternatives Considered

- One generated crate holding daemon, CLI and queries. Rejected because the
  CLI would link axum, rmcp and sqlx, and sqlx needs one crate per database.
- Defining `Stores` in `daemon`. Rejected because `service` functions take
  `&Stores` and `service` cannot depend on `daemon`, which depends on it.
- Hosting the bridge parity test in `desktop`. Rejected (run-phase-j.21)
  because the test needs the `sc-runtime` fixture, which would give `desktop`
  an edge to `sc-runtime`.
- Giving only `daemon` the `sc-script` edge and running scripts there.
  Rejected because a script's store calls would then bypass `service`, which
  holds the stores and the script runners.
- Defining `Stores` in `api-types`. Rejected because `api-types` would then
  depend on the store crates and, through them, put sqlx into the CLI.

### Implementation

Enforced by: the criteria of [REQ-RUN-0354](requirements.md) and [REQ-RUN-0355](requirements.md), run per fixture by the
fixture matrix ([REQ-RUN-0701](requirements.md)): `cargo metadata --format-version 1` in
the rendered project shows the required edges of point 1, and sqlx appears
under `[dependencies]` only in `store-*` manifests; for point 5,
`cargo tree -p cli -e normal --prefix none` prints no line beginning with
`sqlx `, `axum `, `rmcp `, `sc-runtime `, `service `, `daemon ` or a `store-`
crate name followed by a space; `arch-qa` review of `template/` for point 3.

### Related Documents

- [REQ-RUN-0301](requirements.md): owner of the generated workspace layout and
  the two OPEN questions.
- [REQ-RUN-0354](requirements.md): owner of the required edges of each crate.
- [REQ-RUN-0355](requirements.md): owner of the forbidden edges of each crate.
- [REQ-RUN-0003](requirements.md): generated projects name framework crates by
  version, including optional `sc-cron` when selected.
- [NFR-RUN-0001](requirements.md): a CLI built as its own selection links none of axum, rmcp
  or sqlx.
- [ADR-RUN-0003](architecture.md): the `server` cargo feature and the library crate graph.
- [ADR-RUN-0301](architecture.md): one store crate per database backend.
- [ADR-RUN-0302](architecture.md): `api-types` structs shared by `daemon` and `cli`.
- [ADR-CMD-0003](sc-command/architecture.md): the `server` cargo feature of `sc-command`.
- [NFR-RT-0001](sc-runtime/requirements.md): the public surface of `sc-runtime`, which a
  re-export would extend.

## ADR-RUN-0304: CLI commands are two pure functions, tested without a daemon

**Status:** Deferred — architecture reopened
**Decision Date:** 2026-09-20  
**Source:** direction given by the owner on 2026-09-20 (reduce the complexity of testing a CLI that posts and gets over HTTP; generated code with generated tests can be proven in a unit test without a daemon); the two-function shape is decided in this document and is pending the owner's confirmation  

**Disposition Date:** 2026-09-21
**Disposition:** The pending two-function shape is not part of Phase A. The
post-core direction is attribute-generated CLI testing, to be evaluated using
the completed runtime and minimal generated application. The text below is
preserved as rejected-for-Phase-A design history and is not binding on Phase A.

### Context

A generated CLI command is thin: it builds an `api-types` request from its
arguments, sends it over HTTP with `sc_transport::Client`, and prints the
envelope that comes back. The usual way to test such a CLI is to run its
binary against a running daemon. That is slow and needs a daemon, and on a
developer's machine it collides with the daemon in use. Since the CLI
auto-starts a daemon by default ([ADR-RUN-0204](architecture.md)), a test
whose daemon is unreachable would make the CLI start a real, detached daemon
on the developer's machine ([ADR-RUN-0009](architecture.md)).

### Decision

1. Each generated CLI command is two pure functions, request construction
   (arguments to HTTP method, route path and the JSON body to post) and
   result rendering (envelope
   or transport error to output text and exit status), with the HTTP call
   between them in the command's entry point.
2. The template ships unit tests of both functions for every example
   command. They need no daemon, socket, network or child process.
3. Host-run tests MUST NOT run the CLI binary at all. A host-run
   test that needs the CLI's path to a fixture daemon composes the two
   functions with `sc_transport::Client` inside the test process.
4. No mock transport, transport trait or other test-only abstraction is
   added.
5. One end-to-end run of the real binaries exists and runs only on an
   isolated machine.
6. This binds the template's commands. A project may write later commands
   differently, and nothing in the four library crates enforces the shape.
7. Auto-start ([ADR-RUN-0204](architecture.md)) runs in the command's entry
   point, between the two functions, never inside either of them. The
   rendering function sees `DaemonNotRunning` only when auto-start is
   disabled or failed.

**OPEN:** how the route path is kept the same in the CLI and the daemon (a
shared constant, or reliance on the tests of points 3 and 5) is undecided;
[REQ-RUN-0312](requirements.md) owns the question.

### Consequences

A command's behaviour is proven in milliseconds, in every project, from the
moment of generation. `just test` on a developer's host needs no daemon for
the CLI and cannot trigger auto-start. What the unit tests do not reach is
covered elsewhere: the transport by `sc-transport`'s tests, the handler by
fixture tests, and type agreement by the shared `api-types` structs
([ADR-RUN-0302](architecture.md)). The route string is the one thing the
compiler does not check, which is why it is recorded as OPEN.

### Alternatives Considered

- Test the CLI by running its binary against a `DaemonFixture` daemon on the
  host. Rejected: it is slow, it proves mostly the transport and the server,
  which are tested elsewhere, and with auto-start on by default it can start
  a real daemon on the developer's machine.
- Abstract the transport behind a trait and test the CLI against a mock.
  Rejected: it adds code and an abstraction that exist only for tests, which
  [ADR-RUN-0008](architecture.md) rules out, and a mock can drift from the
  real client.
- Test the CLI only end to end on an isolated machine. Rejected as the only
  test: it leaves a developer with no fast check of a command on the host.

### Implementation

**Enforced by:** the success criteria of [REQ-RUN-0312](requirements.md)
(`cargo test -p cli` passes with no daemon and no network; no host-run test
spawns the `cli` binary; no mock transport or test-only trait in
`template/`); for point 5, the isolated-machine criteria of
[REQ-RUN-0310](requirements.md) and [REQ-RUN-0206](requirements.md), run on
the CI runner by the fixture matrix ([NFR-RUN-0010](requirements.md));
`arch-qa` review of commands added to `template/` for I/O inside the two
functions.

### Related Documents

- [REQ-RUN-0312](requirements.md): owns the behaviour and the route-path question
- [REQ-RUN-0302](requirements.md): the example operation and its host-run test
- [REQ-RUN-0201](requirements.md): one operation, three surfaces, one path to SQL
- [NFR-RUN-0010](requirements.md): what may run on a developer's host
- [ADR-RUN-0009](architecture.md): no test daemon; isolated machine as the escape path
- [ADR-RUN-0204](architecture.md): the CLI auto-starts the daemon
- [ADR-RUN-0302](architecture.md): one `api-types` struct shared by all surfaces

---

## ADR-RUN-0401: Generation pipeline and the `answers.schema.json` contract

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: the Wyvern wizard and the tool-per-job rule stated by the owner; the schema contract, rendering by `cargo-generate` and `sc-compose`, the Python driver and fixture-matrix CI are design recommendations accepted for sprint planning. The `cargo-generate` behaviour the design marks as unverified is held separately in ADR-RUN-0402  

### Context

A new project is generated from a set of options (project name, `db`, `mcp`,
licence).
The private repository `p3-nuget-template` already proved a pipeline for
this: a Wyvern wizard emits an answers JSON file, a JSON Schema validates it,
and a driver script renders the project. That repository uses a custom render
engine; for Rust, `cargo-generate` already exists. The agent-facing documents
`AGENTS.md` and `CLAUDE.md` must stay validated Jinja with frontmatter to
match the sc-ai-cli templates, and `cargo-generate`'s Liquid and Jinja both
use `{{ }}`, so one engine cannot render both kinds of file.

This ADR holds the pipeline shape, which is accepted. The `cargo-generate`
mechanics it uses are recorded in Active
[ADR-RUN-0402](architecture.md). Sprint a-1 proved them.

### Decision

1. `wizard/answers.schema.json` MUST be the single, versioned definition of
   every generation option: names, types, defaults, enums and conditional
   requirements.
2. The placeholder keys in `template/cargo-generate.toml` MUST equal the
   schema's property keys except for the project-name key. One named constant
   exempts that key, because `cargo generate` takes the project name through
   `--name` and not through a placeholder. A unit test under `tests/unit/`
   MUST assert the two sets are equal aside from that one key, and it MUST
   exempt nothing else.
3. `cargo-generate` MUST render the Rust workspace from `template/`, from a
   values file that the driver writes from the validated answers, with no
   prompt.
4. Options MUST include or exclude whole files (for example
   `crates/store-postgres`, `daemon/src/mcp.rs`), not only lines inside files.
5. `AGENTS.md.j2` and `CLAUDE.md.j2` MUST NOT be rendered by `cargo-generate`.
   The driver MUST render them with `sc-compose` from the same answers and
   remove the `.j2` sources from the generated project.
6. The driver MUST be the Python script `scripts/new_project.py`, exposed as
   `just new <dest>`. Its steps, in order: run the wizard unless `--var-file`
   is given; validate the answers against the schema; write `values.toml`;
   run `cargo generate` with `--allow-commands` so the post hook in
   [ADR-RUN-0402](architecture.md) can prefix package names, then `cargo fmt --all`
   in the generated project; run `sc-compose`; run `just setup`, `just lint`,
   `just test`, `just build-cli`, and `just build-daemon` in the generated
   project. Sprint a-6 implements the `--var-file` path. The wizard UI is a
   later sprint. Amended 2026-10-26.
7. The driver MUST support three entry modes that all produce the same answers
   JSON: the interactive wizard; `--prefill <json>` (agent-written guesses
   merged into the wizard for human review); `--var-file <answers.json>`
   (no wizard, no prompts).
8. Template CI MUST run `just new`, then `just setup`, then `just lint`, then
   `just test`, then `just build-cli`, then `just build-daemon` for each file
   in `wizard/fixtures/*.json`. Wyvern is not required.
9. `wizard/` and `scripts/` MUST sit beside `template/` and MUST NOT be inside
   it, so nothing of them is copied into a generated project.
10. The `cargo-generate` mechanics that realise points 3, 4 and 5 (the command
    line, conditional `ignore` lists, the `exclude` list, placeholder syntax
    and the version pin) are Active [ADR-RUN-0402](architecture.md). Sprint
    a-1 confirmed those facts, so this mechanism stands. Points 1 to 9 do
    not change with that confirmation.

The schema version field is `x-schema-version`, an integer at the root of
`answers.schema.json`. Bump it when a breaking option change ships. v0.1
shipped `1`. Sprint `b-8` ships `2` with the six `db` values in
[REQ-RUN-0326](requirements.md). Amended 2026-10-25.

Stderr from `--var-file` is one line, `<code> <cause> — <recovery>`, using
U+2014. Wizard modes may print `[run-wizard]` diagnostics first; the last
line is still that inventory row. There is no uncoded `ERROR:` line.
`GEN.STEP_FAILED` puts the failed pipeline step in the cause. The
inventory is:

| Failure | Code | Cause | Recovery |
|---|---|---|---|
| schema-invalid answers | `GEN.SCHEMA_INVALID` | answers fail `wizard/answers.schema.json` | fix the file; cargo is not called; the destination is not created |
| reserved database | `GEN.DB_RESERVED` | historical: v0.1 refused `db` of `postgres` or `both` | sprint `b-8` removes this check; a `db` value outside the six-value enum fails as `GEN.SCHEMA_INVALID` |
| invalid project name | `APP.INVALID_NAME` | name fails the project-name `pattern` in `wizard/answers.schema.json` | fix the name to that pattern; the destination is not created |
| missing sc-compose | `GEN.TOOL_MISSING` | `SC_COMPOSE` unset and `sc-compose` not on `PATH` | set `SC_COMPOSE` or install `sc-compose` on `PATH`; `cargo generate` does not run |
| bad `SC_COMPOSE` override | `GEN.TOOL_MISSING` | `SC_COMPOSE` does not point at an executable file | set `SC_COMPOSE` to the sc-compose binary; `cargo generate` does not run |
| cargo missing | `GEN.TOOL_MISSING` | cargo is not on `PATH` | install cargo on `PATH`; later steps do not run |
| wrong cargo-generate version | `GEN.TOOL_MISSING` | cargo-generate is not 0.25.1 | install cargo-generate 0.25.1; `cargo generate` does not run |
| cargo-generate won't start | `GEN.TOOL_MISSING` | cargo generate could not start | install cargo-generate 0.25.1; `cargo generate` does not run |
| tool missing on `PATH` | `GEN.TOOL_MISSING` | the tool name is not on `PATH` | install that tool on `PATH`; later steps do not run |
| missing Wyvern | `GEN.TOOL_MISSING` | `WYVERN_BIN` unset and `wyvern` not on `PATH` | set `WYVERN_BIN` or install `wyvern` on `PATH`; `cargo generate` does not run |
| unresolved `WYVERN_BIN` | `GEN.TOOL_MISSING` | `WYVERN_BIN` is set but does not resolve to an executable | set `WYVERN_BIN` to the wyvern binary path; `cargo generate` does not run |
| Wyvern runtime failure | `GEN.TOOL_MISSING` | wyvern exited with a non-zero status | fix Wyvern or the wizard UI; `cargo generate` does not run |
| missing jsonschema | `GEN.TOOL_MISSING` | jsonschema is not installed | pip install jsonschema==4.26.0; `cargo generate` does not run |
| wizard cancel or dismiss | `GEN.WIZARD_CANCELLED` | wizard cancelled or dismissed | finish the wizard; the destination is not created |
| destination conflict | `GEN.DEST_CONFLICT` | the destination path exists | choose an absent path |
| pipeline step | `GEN.STEP_FAILED` | step is `values`, `cargo-generate`, `sc-compose`, `setup`, `lint`, `test`, `build-cli`, or `build-daemon` | fix it or remove the partial destination; later steps do not run |

Wizard acquisition uses those rows. A runner-side schema reject is
`GEN.SCHEMA_INVALID`. A runner-side project-name reject is
`APP.INVALID_NAME`. `[run-wizard]` lines may precede the inventory line. The
last line is the code an agent selects. `--var-file` prints no runner lines.
A schema-valid finish that the driver then rejects keeps the runner
diagnostics and ends with the driver's inventory line.

### Consequences

Each job uses an existing tool (`cargo-generate`, `sc-compose`, Wyvern) and
this repository writes no render engine. Plain `cargo generate` on `template/`
still works without Wyvern or the driver when it is passed `--allow-commands`.
The post hook needs `python3` on `PATH`. Placeholders still supply prompts and
defaults. Amended 2026-10-26. Python is a prerequisite for the driver; a Rust binary can
replace it later. The schema is also consumed by the sc-lint project, so it is
a published contract.

Other Active ADRs may depend on this shape: the driver gains one sc-lint step
([ADR-RUN-0005](architecture.md)), and the fixture matrix is the enforcement
mechanism of several ADRs in this file.

### Alternatives Considered

- A custom render engine, as `p3-nuget-template` has. Rejected because
  `cargo-generate` already does the job for Rust.
- A CI matrix built on `cargo-generate-action`. Rejected in favour of running
  the repository's own driver with `--var-file`, so CI exercises the same
  path people and agents use.
- Rendering the agent documents with Liquid. Rejected because they must stay
  validated Jinja matching the sc-ai-cli templates.
- A wizard-only flow with no `--var-file`. Rejected because CI and agents
  cannot answer prompts.

### Implementation

**Enforced by:** the `tests/unit/` tests (schema validity, key-set equality
between `answers.schema.json` and `cargo-generate.toml`, invalid fixtures
failing before `cargo generate` runs); the fixture matrix in
`.github/workflows/` described in point 8; for point 9, the criterion of
[REQ-RUN-0301](requirements.md) that a rendered project contains no file from `wizard/` or
`scripts/` and no `.j2` file.

### Related Documents

- [REQ-RUN-0401](requirements.md) through [REQ-RUN-0403](requirements.md): the schema, the key-set test and the
  valid and invalid fixtures.
- [REQ-RUN-0501](requirements.md) through [REQ-RUN-0503](requirements.md): the driver pipeline, non-interactive
  mode and the green-with-no-edits gate.
- [REQ-RUN-0303](requirements.md) through [REQ-RUN-0306](requirements.md): v0.1 options, the limit on in-file
  Liquid, `sc-compose` rendering and plain `cargo generate`.
- [REQ-RUN-0601](requirements.md) through [REQ-RUN-0603](requirements.md): the Wyvern wizard and its three entry
  modes.
- [REQ-RUN-0701](requirements.md): fixture-matrix CI.
- [ADR-RUN-0402](architecture.md): the `cargo-generate` mechanics. Sprint a-1 made that ADR Active.

---

## ADR-RUN-0402: `cargo-generate` mechanics used by the generation pipeline

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-09-19
**Last Updated:** 2026-12-25
**Owner:** Rand Lee
**Decision Date:** 2026-09-19

Amended: 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn): point 6 refers to ADR-RUN-0305 point 12 for `[lib]` naming; version 1.1.0 adds the Raptor header fields and the Rationale section.
Amended: 2026-10-26 by sprint b-8. The post hook, `hooks/prefix_packages.py`, and `--allow-commands` are part of the generate command.
Source: sc-runtime design, 2026-09-19: the design describes these `cargo-generate` behaviours and marks them as unverified, to be confirmed by the spike before anything relies on them. Split out of ADR-RUN-0401 so that it holds only accepted decisions
Acceptance: made Active, or amended, by sprint a-1. Amended again 2026-10-26.

### Context

[ADR-RUN-0401](architecture.md) fixes the pipeline: `cargo-generate` renders
the Rust workspace from `template/` with no prompt, from a values file; options
include or exclude whole files; `AGENTS.md.j2` and `CLAUDE.md.j2` reach the
generated project unrendered so that `sc-compose` can render them. Each of
these relies on a `cargo-generate` behaviour that sprint a-1 verified on
cargo-generate 0.25.1. That is the pinned version.

The problem is that the design described these behaviours without verifying them (Source). The forces: the pipeline must not rely on an unverified tool behaviour; options must include or exclude whole files with no prompt; the agent documents must stay unrendered Jinja for `sc-compose`; and the driver should not rewrite lines inside a generated `Cargo.toml`.

### Decision

1. `template/cargo-generate.toml` defines one placeholder per option, of type
   `string`, `bool` or `array`, each with its own prompt and default.
2. Whole files are included or excluded through conditional `ignore` lists in
   `cargo-generate.toml`, keyed on a placeholder value (for example
   `crates/store-postgres`, `daemon/src/mcp.rs`).
3. `AGENTS.md.j2` and `CLAUDE.md.j2` are listed under `exclude` in
   `cargo-generate.toml`, which copies them byte-for-byte without Liquid
   rendering.
4. The driver writes the validated answers as a `[values]` TOML file and runs
   `cargo generate --path template --template-values-file values.toml --name <project> --silent --allow-commands`.
   That command runs with no prompt, including when a value is an `array`.
   `--allow-commands` is required. Without it, cargo-generate refuses the
   post hook in point 6. Plain `cargo generate` passes `--allow-commands` too.
   Amended 2026-10-26.
5. `cargo-generate` is pinned to the version recorded by sprint a-1, in the
   driver's tool check and in CI.
6. `template/cargo-generate.toml` `[hooks] post` runs
   `hooks/drop-template-exclude.rhai` after Liquid. The hook replaces the
   checkout `Cargo.toml` with `workspace.template.toml`, runs
   `python3 hooks/prefix_packages.py <project> . <db>`, and deletes the hook
   files. The script prefixes every generated package name with the project
   name (`<project>-<role>`) and, for a two-store layout, installs that
   layout's adaptor manifest and `engine.rs` inside `crates/store-adaptor`.
   Package and `[lib]` naming follow [ADR-RUN-0305](architecture.md) point 12.
   This point records the hook. The driver does not rewrite lines inside a `Cargo.toml`.
   The same `cargo generate` step then runs `cargo fmt --all` in the generated
   project so a removed Liquid line does not fail rustfmt. Amended 2026-10-26.

Points 1 to 4 were verified by sprint a-1. Point 6 is the b-8 amendment. The
evidence rows for points 1 to 4 are defined in
[REQ-RUN-0102](requirements.md). The right-hand column below is a non-normative
summary of those rows:

| # | Fact | Evidence row in REQ-RUN-0102 |
|---|---|---|
| 1 | On the `cargo-generate` version pinned by sprint a-1, `cargo-generate.toml` accepts `string`, `bool` and `array` placeholders, a conditional `ignore` list and an `exclude` list; the exact syntax of each is known | V3a: a scratch `cargo-generate.toml` using every one of these constructs, copied into the record, that the pinned version parses without error |
| 2 | A conditional `ignore` list includes or excludes a whole file | V3b: two runs of the scratch template that differ only in one `bool` value; the conditionally ignored file is present in one output and absent in the other |
| 3 | `cargo generate` with `--template-values-file` and `--silent` runs with no prompt, including when a placeholder is an `array` | V4a: the command line used; run with stdin closed it exits 0 and prints no prompt, and the output contains the `string`, `bool` and `array` values |
| 4 | A file listed under `exclude` is copied without rendering | V4b: a `.j2` file containing `{{ }}` expressions is byte-identical in the template and in the generated output |

The right-hand column summarises the rows; the rows in
[REQ-RUN-0102](requirements.md) are the definition of "proven".


### Rationale

The design marked these `cargo-generate` behaviours as unverified (Source, 2026-09-19), so each one the pipeline relies on was proven on the pinned version before use, with evidence rows defined in [REQ-RUN-0102](requirements.md). Pinning the version that sprint a-1 verified keeps the driver and CI on behaviour that is known to hold. Doing package prefixing and adaptor installation in the post hook (sprint b-8) keeps the driver from rewriting lines inside a `Cargo.toml`.

### Consequences

Sprint a-1 proved V3a, V3b, V4a, and V4b on cargo-generate 0.25.1
(`cargo generate --version` prints `cargo generate-generate 0.25.1`). That is
the pin for the driver tool check and for CI.

Plain `cargo generate` on `template/` still builds a workspace without Wyvern
and without the driver. It must pass `--allow-commands`, and `python3` must
be on `PATH`, because the post hook prefixes package names. A two-store value
of `db` also makes that hook install one `crates/store-adaptor` directory.
Amended 2026-10-26.

Positive: every relied-on behaviour has evidence on the pinned version, and the driver stays free of `Cargo.toml` rewriting. Negative: the pipeline is bound to the pinned `cargo-generate` version, so a version change needs the evidence rows rerun; plain `cargo generate` needs `--allow-commands` and `python3`; and the destination directory must already exist.

An array `default` is accepted only when `choices` is also set. Working
syntax, copied from `examples/spike/generate-scratch/template/cargo-generate.toml`:

```toml
[template]
cargo_generate_version = ">=0.23.0"
exclude = ["AGENTS.md.j2"]

[placeholders.project_label]
type = "string"
prompt = "Project label?"
default = "demo"

[placeholders.use_extra]
type = "bool"
prompt = "Include the extra file?"
default = true

[placeholders.tags]
type = "array"
prompt = "Tags?"
choices = ["alpha", "beta", "one", "two"]
default = ["alpha", "beta"]

[conditional.'use_extra == false']
ignore = ["extra.txt"]
```

Two `cargo generate --path <template> --template-values-file <file> --name spike-proof --destination <existing-dir> --silent` runs, stdin closed, differed only in `use_extra`. Both exited 0 and printed no prompt. Rendered output contained `label=from-file`, `extra=true` or `extra=false`, and `tag=one` / `tag=two`. `extra.txt` was present only for `use_extra = true`. `cmp` of the excluded `AGENTS.md.j2` exited 0. The destination directory must already exist; `cargo generate` creates `<destination>/spike-proof` inside it.


### Alternatives Considered

- A `cargo-generate` hook script was held as the fallback if conditional
  `ignore` did not work. Sprint b-8 uses the hook for a different job:
  prefixing package names, and installing the two-store adaptor manifest,
  which conditional `ignore` cannot do without rewriting lines inside a
  manifest. Conditional `ignore` remains the way whole files are included or
  excluded. Amended 2026-10-26.
- Passing each option with `--define` on the command line. Rejected as the
  first choice because a values file written from the validated answers
  carries `array` values and keeps the command line fixed.
- Renaming the agent documents so that `cargo-generate` does not see `{{ }}`
  in them. Rejected because they must stay validated Jinja files that
  `sc-compose` reads as they are.

### Implementation

Enforced by: before acceptance, the scratch template and values file of
sprint a-1, which produce the evidence of rows V3a, V3b, V4a and V4b of
[REQ-RUN-0102](requirements.md). After acceptance: the fixture matrix
([REQ-RUN-0701](requirements.md)), which runs the pinned `cargo-generate` through the
driver for every fixture; the criteria of [REQ-RUN-0301](requirements.md) (a file that an
option excludes is absent from the rendered project) and of
[REQ-RUN-0305](requirements.md) (the agent documents are rendered by `sc-compose` and no
`.j2` file remains).

### Related Documents

- [REQ-RUN-0102](requirements.md): owner of the evidence rows V3a, V3b, V4a and V4b and of
  the version record. Sprint a-1 moved this ADR from Proposed to Active.
- [ADR-RUN-0401](architecture.md): the accepted pipeline shape these mechanics serve.
- [REQ-RUN-0303](requirements.md) through [REQ-RUN-0306](requirements.md): options, the limit on in-file
  Liquid, `sc-compose` rendering and plain `cargo generate`; their mechanism
  clauses follow this ADR, which sprint a-1 made Active.
- [REQ-RUN-0501](requirements.md) and [REQ-RUN-0502](requirements.md): the driver's `cargo generate` step and
  its non-interactive mode.
- [REQ-RUN-0701](requirements.md): fixture-matrix CI.

## ADR-RUN-0011: No blocking sleep or `block_on` on the hot path; no `Mutex` guard across `.await`

**Status:** Active  
**Decision Date:** 2026-10-25  
**Version:** 0.2.0
**Last Updated:** 2027-01-02

### Context

[ADR-RUN-0007](architecture.md) already forbids blocking a Tokio worker on a request path. The calls that stall a worker, or that stretch the writer's 1 ms coalesce window out to the OS timer, were not rules in `sc-lint-runtime` 0.8.0 when this record was first decided; `sc-lint` 0.8.5 added them (sc-lint#640, PR #846), and this repository pins 0.8.9.

`std::thread::sleep`, `std::thread::sleep_until`, and `block_on` block the thread that calls them, and they are call names a static check can see. Awaiting a Tokio timer (`tokio::time::sleep`, `tokio::time::sleep_until`, `tokio::time::timeout`) does not block a worker; the owner: "Async wait isn't a sleep" and "The ban on sleep was to force async delays." A `std::sync::Mutex` guard held across `.await` is a lifetime. A grep cannot see it. `SCB-RUNTIME-007` and `clippy::await_holding_lock` can, and it is not part of `cargo clippy -D warnings`.

### Decision

1. Production code under `crates/` and `template/` MUST NOT call `std::thread::sleep`, `std::thread::sleep_until`, `Runtime::block_on`, `Handle::block_on`, or `futures::executor::block_on`.
2. Production code MUST NOT hold a `std::sync::Mutex` guard across `.await`.
3. `yield_now` is legal. It is how the rusqlite writer fills its batch budget. Awaiting a Tokio timer (`tokio::time::sleep`, `tokio::time::sleep_until`, `tokio::time::timeout`) is the intended way to delay in async code.
4. The `runtime` analyzer of `sc-lint` enforces points 1 and 2 through rules `SCB-RUNTIME-003` (`std::thread::sleep`), `SCB-RUNTIME-004` (`std::thread::sleep_until`), `SCB-RUNTIME-006` (`block_on` forms) and `SCB-RUNTIME-007` (`std::sync::Mutex` guard live at `.await`), listed in `fail_rules` in `sc-lint.toml`. Rule `SCB-RUNTIME-005` (Tokio timers) is not enabled, because point 1 does not ban them. The analyzer checks non-test source only, so code under a `cfg` that requires `test` is exempt.
5. Rule `SCB-RUNTIME-007` checks point 2 automatically. Review of a `std::sync::Mutex` guard held across `.await` is mandatory on every change that adds a lock or an `.await`. `arch-qa` performs that review as a backstop.
6. A local allow is legal only where a corner case must break the practice, and the reason is written on the allow. That case is usually test code. The production path, including the hot path, follows points 1 and 2. A profile-wide or file-wide exclusion is not that allow.
7. Tests drive time with a paused Tokio clock or controlled inputs, never wall-clock waits (owner: "There are also deterministic test concerns").

### Rationale

- Source: owner, 2026-10-25. These crates run on macOS, Linux, and Windows, and some sit on a high-rate write path. The rusqlite writer drains with `yield_now` inside a 1 ms budget. [sc-lint#640](https://github.com/randlee/sc-lint/issues/640) asked `sc-lint-runtime` for the rules; sc-lint 0.8.0 did not have them (historical; shipped in 0.8.5).
- Owner, 2027-01-02: "Async wait isn't a sleep" and "The ban on sleep was to force async delays." A blocking sleep stalls a worker; an awaited Tokio timer yields it.

### Consequences

Amendment 0.2.0 (2027-01-02): point 1 bans only blocking calls; Tokio timers leave the list and the grep. Owner, verbatim: "Async wait isn't a sleep" and "The ban on sleep was to force async delays. There are also deterministic test concerns but that doesn't appear to be a concern here." Owner decision, 2027-01-02: enforcement moves from the grep to the `sc-lint` `runtime` analyzer (shipped in 0.8.5, pinned at 0.8.9).

`scripts/adr_run_0011_grep.py` is deleted when the `SCB-RUNTIME` rules are enabled in `fail_rules`. Points 1 and 2 are checked by `sc-lint` on every `just lint`.

**Positive:**

- Points 1 and 2 are both checked by a tool, so a guard held across `.await` no longer depends on review alone.
- Async code delays by awaiting a Tokio timer without a lint exception.

**Negative:**

- The ban now depends on the `sc-lint` analyzer; a regression in its rules goes unseen until the `arch-qa` backstop catches it.

### Alternatives Considered

- Waiting for sc-lint#640 with no interim check. Rejected at the time (historical); the rules have since shipped.
- Keeping the `just lint` grep after the rules shipped. Rejected by the owner on 2027-01-02: the `sc-lint` rules replace it.
- Treating a grep for `Mutex` or `.lock()` as the point 2 check. Rejected. It flags locks that are dropped before `.await` and misses a guard that is still in scope.

### Related Documents

- [ADR-RUN-0007](architecture.md): async end to end on Tokio.
- [NFR-RUN-0002](requirements.md): the request-path ban on `block_on` and `std::thread::sleep`.
- [sc-lint#640](https://github.com/randlee/sc-lint/issues/640): the `sc-lint-runtime` rules that retire the grep.

## ADR-RUN-0015: Benchmark campaigns in a controlled environment

**Status:** Active  
**Version:** 0.3.0  
**Decision Date:** 2026-10-27  
**Created:** 2026-10-27  
**Last Updated:** 2026-12-08  
**Owner:** arch-ai  

### Context

Benchmark timing data is meaningful only on a stable, controlled host; on a shared or variable host, noise hides or invents regressions. GitHub Actions runners are not a controlled benchmark environment and must not be treated as regression authority ([NFR-RUN-0005](requirements.md)). Releases still need evidence that performance has not regressed, so publishing depends on results that can only be produced outside hosted CI.

### Decision

1. Benchmarks are **automated procedures**: agents follow `.claude/skills/benchmark-run/SKILL.md` (the `/benchmark-run` skill), which drives `scripts/benchmark/` recipes (`just --justfile scripts/benchmark/justfile …`) and subsystem `campaign.py` runners. This is repeatable automation, not ad-hoc manual timing.
2. **Authoritative timings** come only from a **controlled benchmark environment**. The primary reference host is **`atmbench@rand-m5`** (SSH). Campaign JSON records git SHA, `rustc` version, subsystem, cases, and a **host label** (`SC_BENCH_HOST_LABEL` or hostname). Gate thresholds live in `release/benchmark-thresholds.toml`; there is no `baselines.json` (amended 2026-12-07, phase-h).
3. **Default PR CI and root `just test`** do not run benchmark campaigns. CI may compile ignored bench tests; it does not produce benchmark regressions.
4. A passing benchmark is required for publish preflight. The owner may waive this requirement in extraordinary circumstances.
5. HTML benchmark reports are saved under `site/`.
6. Every benchmark campaign run for a release, including a failed one, is committed as data, and preflight judges the newest committed campaign that names the measured source commit, so a later failure cannot be hidden behind an earlier pass.
7. Preflight fails closed when the committed campaign data is missing or invalid, contains skipped cases, contains baseline failures, or when the release source differs from the measured source in a measured file. A measured file is any file the benchmark build or harness reads; added campaign data does not count.

### Alternatives Considered

- **Run benchmark campaigns in hosted CI runners:** rejected because runner hardware and load vary, so timings are not comparable between runs.
- **Ad-hoc manual timing by developers:** rejected because it is not repeatable and records no comparable host or build data.
- **Publish without a benchmark pass:** rejected because a performance regression could ship unnoticed; the owner waiver covers the rare case where waiting is worse.

### Rationale

Owner ruling: Owner, 2026-10-27. Sprint plan: [sprint-b-11-benchmark-monty-reports.md](plans/phase-b/sprint-b-11-benchmark-monty-reports.md).

### Consequences

- Positive: release timings are comparable across runs, and a regression blocks publishing unless the owner waives it.
- Positive: HTML reports have one known home under `site/`.
- Negative: every campaign run, including failed ones, adds committed data, so the repository grows with each release attempt.
- Negative: publishing depends on access to the `atmbench` controlled host; operators coordinate that access, and a host outage delays releases or forces an owner waiver.
- Negative: hosted CI gives no benchmark signal, so regressions are found only when a campaign is run.

### Related Documents

- [ADR-RUN-0011](architecture.md), [ADR-RUN-0025](architecture.md).
- [NFR-RUN-0005](requirements.md), [REQ-RUN-0005](requirements.md).

## ADR-RUN-0306: General database commands ship on CLI, MCP, and HTTP

**Status:** Active  
**Decision Date:** 2026-10-25  
**Source:** Owner, 2026-10-25, recorded as [REQ-RUN-0331](requirements.md).

### Decision

1. A layout that has a store renders general database commands on the CLI, MCP, and HTTP. The set includes `delete row <table> <id>`. The commands are on by default.
2. An application command calls the same delete operation through its own CLI command, MCP tool, and HTTP route. The worked example remains `widget.create` and `widget.get`.
3. A flag removes the general commands from those three surfaces. A layout with no database renders none of them.
4. The consumer adaptor moves rows. These commands do not add a command registry. Framework crates do not move rows.

### Related Documents

- [REQ-RUN-0331](requirements.md), [REQ-RUN-0302](requirements.md), [ADR-RUN-0001](architecture.md).

## Sprint a-1 evidence record

This section is the compatibility evidence for sprint a-1. The spike under
`examples/spike` is disposable. a-7 deletes it. It is not a production crate
and it does not start a test daemon.

**Platform:** GitHub Actions ephemeral runner, `ubuntu-latest` (Linux). A
developer host is not the acceptance environment.  
**Workflow:** `.github/workflows/phase-a-spike.yml`.
It runs on pull requests, on pushes to `sprint/a-1-compatibility-spike` and
`main`, and on `workflow_dispatch`.  
**Commands,** from `examples/spike`:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
./boundary-proof/run.sh
```

The workflow installs Rust 1.99.0 with rustfmt and clippy, `pkg-config`,
`libsqlite3-dev`, and the sc-lint 0.8.0 Linux archive (`sc-lint` and
`sc-lint-boundary` from
`sc-lint_0.8.0_x86_64-unknown-linux-gnu.tar.gz`). The boundary step fails
when a case's `lint_exit` differs from the table below. That script is the
child-process boundary proof; acceptance is this runner, not a developer
host.  
**Tools:** `sc-lint 0.8.0`, `sc-lint-boundary 0.8.0`, `cargo generate-generate 0.25.1`.  
**Rust:** `rustc 1.99.0`.  
**Evidence:** acceptance is a green run of
`.github/workflows/phase-a-spike.yml` on `ubuntu-latest` for the commit that
contains this workflow. Version rows below are the lockfile resolutions the
job builds with `--locked`.

The server feature binds a Unix domain socket.
`examples/spike/stack/src/lib.rs` compiles that module only under `cfg(unix)`
and emits `compile_error` on any other target. `examples/spike/cli` does the
same for `reqwest`'s Unix socket client. The `put_note` async test stores its
SQLite file in a `tempfile` directory so parallel tests do not share one path.
No cargo test starts the server. The socket transcript below records the
call sites that this workflow compiles and tests. It is not a developer-host
acceptance run. There was no instance root and no `daemon.lock`.
NFR-RUN-0010's isolation marker is still open, so this spike is not an
isolated-machine daemon-process proof.

### Resolved versions

Taken from `cargo tree` in `examples/spike` with `--offline`, and from
`cargo generate --version`.

| Crate | Resolved | Spike requirement |
|---|---|---|
| `axum` | 0.8.9 | `0.8.9` on the `server` feature |
| `utoipa` | 5.5.0 | `5` (utoipa-axum 0.2 requires utoipa 5; utoipa 6 is a later line) |
| `utoipa-axum` | 0.2.0 | `0.2.0` |
| `rmcp` | 3.7.0 | `~3.7` in `examples/spike/stack/Cargo.toml`, the only spike manifest that names `rmcp` |
| `sqlx` | 0.9.0 | `0.9.0`, features `runtime-tokio` and `sqlite` |
| `reqwest` | 0.13.5 | `0.13` on `spike-cli` |
| `schemars` | 1.2.3 | `1` |
| `clap` | 4.6.7 | `4` |
| `tokio` | 1.54.1 | `1` |
| `sc-observability` | 1.5.0 | `1.5.0` |
| `sc-observability-types` | 1.5.0 | `1.5.0` |
| `cargo-generate` | 0.25.1 | tool pin, not a Cargo dependency |

Phase A pin for a-4, a-6, and a-7: `sc-observability` 1.5.0 and
`sc-observability-types` 1.5.0. rmcp series for NFR-RUN-0007: 3.7, written
`~3.7`.

`cargo tree -p spike-server -i axum` prints one version, `axum v0.8.9`, reached
from `spike-stack` and from `utoipa-axum v0.2.0`.

### Call sites that compiled against those versions

- `OpenApiRouter::new().routes(routes!(put_note_route)).split_for_parts()`
  (`utoipa_axum` 0.2).
- `StreamableHttpService::new(factory, Arc<LocalSessionManager>, StreamableHttpServerConfig::default().with_legacy_session_mode(false).with_json_response(true))`, then `Router::nest_service("/mcp", mcp)` (`rmcp` 3.7.0). rmcp 3.7 requires a session-manager argument to this constructor; with `legacy_session_mode(false)` the spike uses stateless streamable HTTP only. `LocalSessionManager` here is rmcp transport plumbing, not an application MCP session store. [REQ-RUN-0302](requirements.md) forbids a project session manager in the product template; a-6 may pass the same type when rmcp requires it.
- `SqlitePoolOptions::new().connect_with(SqliteConnectOptions::new().filename(database).create_if_missing(true))` (`sqlx` 0.9.0). Runtime queries, not `query!`.
- `tokio::net::UnixListener::bind(socket)` passed to `axum::serve`. Unix-only, gated by `cfg(unix)` with `compile_error` on other targets.
- `reqwest::Client::builder().unix_socket(&*path)` where `path` is a `PathBuf`, so the argument is `&Path` (`reqwest` 0.13.5).
- `Note` derives `Serialize`, `Deserialize`, `schemars::JsonSchema`, and `utoipa::ToSchema`. REST takes `Json<Note>`. The MCP tool takes `Parameters<Note>`.
- `sc_observability_types::ErrorCode::new_static("SPIKE.PIN")` and `sc_observability::constants::DEFAULT_LOG_FILE_SUFFIX`.

The only SQL is `put_note` in `examples/spike/stack/src/serve.rs`. The REST
handler `put_note_route` and the MCP tool `note_put` both call it.

### V1 and V2

Both true, on axum 0.8.9, utoipa-axum 0.2.0, utoipa 5.5.0, rmcp 3.7.0.

One process, socket `/tmp/spike-a1.542qFr/spike.sock`:

- `curl --unix-socket "$socket" -H 'content-type: application/json' -d '{"key":"spike","body":"ok"}' http://localhost/notes` printed `{"key":"spike","body":"ok"}`.
- `spike-cli --socket "$socket" --key spike --body ok` printed the same body and exited 0.
- `GET /openapi.json` component schemas were `['Note']` and paths were `['/notes']`.
- MCP `initialize` with protocol `2025-03-26` and no session id returned HTTP 200 `{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"rmcp","version":"3.7.0"}}}`.
- `tools/list` returned `note_put` with an `inputSchema` whose properties are `key` and `body`.
- `tools/call` `note_put` with `{"key":"spike","body":"ok"}` returned `{"content":[{"type":"text","text":"{\"key\":\"spike\",\"body\":\"ok\"}"}],"isError":false}`.

The MCP `tools/list` dump question is closed without investigation. Snapshot
tooling is not part of this repository.

### Feature graphs (NFR-RUN-0001 / ADR-RUN-0003)

`cargo tree -p spike-cli -e normal --prefix none` prints no line beginning
with `axum `, `rmcp `, or `sqlx `.

`cargo tree --workspace -p spike-cli -i axum`, `-i rmcp`, and `-i sqlx` each
show that crate on `spike-cli`, because the workspace build unifies the
`server` feature of `spike-stack`.

Closed decision, all three parts: `cargo build -p cli` is the normative
selection; a workspace-wide build is exempt; a client/server crate split is
rejected for v0.1. a-6 owns `cargo tree -p cli -e normal` on the generated
project. a-5 does not run that command. The edge `sc-runtime` → `sc-config`
is absent ([ADR-RUN-0003](architecture.md),
[NFR-RT-0003](sc-runtime/requirements.md)).

### V3a, V3b, V4a, V4b

All true on cargo-generate 0.25.1. An array `default` is accepted only when
`choices` is also set. The working scratch file is
`examples/spike/generate-scratch/template/cargo-generate.toml`, copied into
ADR-RUN-0402. Two `--silent` runs with stdin closed differed only in
`use_extra`. Both exited 0, printed no prompt (`NO_PROMPT`), rendered
`label=from-file` and `tag=one` / `tag=two`, and `cmp` of `AGENTS.md.j2`
exited 0. `extra.txt` was present only when `use_extra` was true.

### Single-crate boundary lint

Command, after copying the fixture to a directory with no ancestor
`Cargo.toml` (the fixtures sit under the `examples/spike` workspace, and
cargo walks upward):

```text
sc-lint lint sc-boundary --root <case>
```

`sc-lint-boundary analyze --root <case> --format text` is how the edge name
is printed. `analyze` exits 0 even when `status=fail`. The exit code that
matters is the `sc-lint lint` exit. `examples/spike/boundary-proof/run.sh`
copies the cases and runs both.

| Case | `sc-lint lint` exit | Result |
|---|---|---|
| `no-workspace` | 3 | `workspace.package.version missing from Cargo.toml`. A package with no `[workspace]` cannot exit 0. |
| `exit-ok` | 0 | One member, `members = ["."]`, `[workspace.package].version`, and `authors`, `edition`, `homepage`, `license`, `repository`, `rust-version` set with `.workspace = true`. |
| `prefix-match` | 0 | Workspace members `app`, `sc-observability`, and `sc-observability-types`. `app` depends only on `sc-observability-types` and forbids `app -> sc-observability`. The logging name does not match the types crate. The two names stay distinct forbidden-edge strings. |
| `direct-forbidden` | 10 | Direct path dependency on `sc-observability`, which the manifest forbids. Analyze prints SCB-DEPENDENCY-003 for edge `app -> sc-observability`. |
| `transitive-only` | 0 | Forbids `app -> leaf` while `leaf` arrives only through `mid`. A transitive workspace edge does not fire. |
| `direct-only-transitive` | 0 | Forbids `proof-runtime -> sc-observability-types` while that crate arrives only through `proof-command`. Direct-only holds when the target is a workspace member. |
| `direct-only-direct` | 10 | The same forbid, with a direct path dependency. Analyze names `proof-runtime -> sc-observability-types`. |
| `external-prefix` | 3 | Depends on crates.io `sc-observability-types` 1.5.0 and forbids `sc-observability`, which is not in the resolve. The diagnostic is an unknown workspace package reference, not a match against the types crate. |
| `external-direct` | 0 | Direct crates.io dependency on `sc-observability-types`, and `forbidden_edges` names that crate. The edge does not fire. |

Path dependencies in a fixture need `version = "0.0.0"` or the lint also
reports `SCB-MANIFEST-002`. `boundaries/planning.toml` needs
`current_sprint = "A.1"` (`<phase>.<step>`). Each boundary file needs `name`.

sc-lint 0.8.0 matches `forbidden_edges` only for a direct edge whose two ends
are workspace members. A crates.io name that is in the resolve is accepted and
does not fire (`external-direct`, exit 0). A name absent from the workspace
and from the resolve makes the command exit 3 (`external-prefix`). The
analyzer can express direct-only for a workspace-member target and cannot
express it for crates.io `sc-observability-types`.

The `sc-runtime` rule for that crate therefore moves to
`cargo tree -p sc-runtime -e normal --depth 1 --prefix none`, which must not
print a line beginning with `sc-observability-types `. The full tree may
print that line when it arrives through `sc-command`. A direct dependency
still fails the depth-1 command. `sc-config` and `sc-transport` still list
`sc-observability-types` as its own `forbidden_edges` string. Criterion 2 of
REQ-RUN-0005 (any line beginning `sc-observability-types `) is what fails
those edges, because the analyzer will not.

a-2, a-3, a-4, and a-5 read this record before writing a manifest. Exit 0 on
a single crate needs a `[workspace]` with `[workspace.package].version`. A
tree with no `[workspace]` exits 3.

The production tool-crate exclusion is enforced across the published crates of the [REQ-RUN-0001](staging/REQ-RUN-0001/requirements.md) member table
by the `production-tool-boundary` lint companion in `sc-lint.toml`: package
identity checks cover normal/build, renamed and target-specific dependencies,
production Rust imports, and Cargo normal/build transitive trees for supported
production features. Dev-only fixtures remain permitted. The Monty registry
and optional adapters are documented in [the generated example](sc-cron/monty-generated-example.md).


### Shared hook environment implementation (B17)

> **Superseded** by [ADR-RUN-0025](architecture.md) and phase-n decisions D3 and D9 (`docs/plans/phase-n/decisions.md`). Kept for history; nothing in this section is deleted.

`sc-cron::HookEnvironment` is the validated, canonical schedule policy;
`HookEnvironmentHost` is separately injected daemon authorization. Names use
portable ASCII identifiers and reject ASCII case collisions. Administrator
process-name, exact dotenv-file, and dotenv-root allowlists default empty.
Absolute normalized file paths are authorized after canonicalization, including
nearest-existing-ancestor resolution for missing suffixes. Bounded regular-file
reads run on the blocking pool. The dotenv parser never evaluates shell or
reads ambient values. Application-owned `EnvironmentReferenceResolver` receives
schedule, variable, opaque locator, and row deadline; missing, denied, unavailable
and invalid provider results use fixed value-free `ENV_REFERENCE` diagnostics.

One occurrence resolves daemon → ordered files → Set/Reference/Clear into an
immutable snapshot before stop, then reuses it for tick, Monty initialization,
and both opt-in CLI adapters. Python starts with `ChildEnv::Only`; direct trusted
callers can explicitly choose Inherit. Monty permits only environment OS reads,
including top-level reads, and denies registered application host calls during
initialization. Retained module globals initialize once per generation;
function-time getenv uses the current occurrence. Executables resolve before
child PATH clearing, independently of configured child working directories.
Windows snapshot names are uppercase and getenv lookup ignores case. Rust jobs
retain their application process environment and reject nonempty schedule policy.

Explicit Set values and opaque reference metadata are intentional plaintext
configuration. Resolved process/file/reference values never persist in registry
writes. Runtime details and reasons redact distinct nonempty snapshot values,
longest first, before caps and fixed diagnostic/recovery assembly. Debug exposes
names/kinds/counts only; trusted raw HookOutput fields remain accessible.
Exact replacement mitigates accidental disclosure and does not isolate hostile
source. The complete first-release SQLite schema is version 1 with canonical
`hook_environment` default `{"dotenv":[],"variables":{}}`; semantic schema checks
reject incompatible unreleased development tables without migrating/overwriting.
The library remains general purpose, with open application host registrations,
no signing/approval gates, and no production dependency on sc-compose or ATM.

## ADR-RUN-0022: New designs start from ports and adapters with four added rules

**Status:** Proposed  
**Version:** 0.1.0  
**Decision Date:** 2026-11-29  

### Context

The existing ADRs of this repository already decide parts of one pattern
without naming it: errors are returned as values
([ADR-RUN-0006](architecture.md)), the crate graph has a fixed direction
([ADR-RUN-0003](architecture.md)), and `sc-cron` takes its row limit as a
value and does not read configuration ([ADR-RUN-0025](architecture.md)).
Reviews of phase e found the same capability written several times, in tests
and across languages, because no record said that a capability has one
implementation. This record names the pattern and states the rules a new
design is measured against.

### Decision

1. The reference pattern for this repository is hexagonal architecture (ports
   and adapters) with onion-style layering. A **port** is a public trait, or
   plain types, through which a capability is consumed. A **driven adapter**
   implements a port for one technology. A **driving adapter** (a CLI, a
   language binding, a server) calls the library and holds no logic of its
   own. The **composition root** is the entry point that builds the adapters
   and passes them in.
2. **Flat layers.** Crates in the same layer of the crate graph MUST NOT
   depend on each other. When one needs a capability of another, the port is
   placed in a lower layer, one crate implements it, and the composition root
   passes it to the other.
3. **Data over code.** A thing that varies (a file format, a provider, a
   limit, a policy) MUST be a value or one adapter module. Adding one MUST
   NOT require an edit to the code that the existing ones share.
4. **Errors as values.** A fallible public operation MUST return a result
   value whose error type carries a stable code. A panic is a bug.
5. **One source of truth.** A fact (a constant, a limit, a default, a rule, a
   capability) MUST be stated or implemented in one place. A second
   implementation of the same capability, in another language or for another
   platform, is allowed only when the first cannot be called from there, and
   the reason is written where the second one lives.
6. These rules bind a design, a plan, and a change that adds a crate, a
   public item, a dependency edge or an implementation of a capability. They
   do not require existing code to be rewritten. Existing code that departs
   from a rule is brought into line when a change replaces it.
7. A departure from rules 2 to 5 is allowed. It MUST be stated, with its
   reason, in the ADR or requirement that governs the code. An unstated
   departure is a review finding.
8. An earlier Active ADR of this repository prevails where it and this record
   differ. The difference is a stated departure under decision 7.

### Rationale

Owner ruling: Owner, 2026-11-29. The pattern and its rules are those of the
Hexide guideline (`randlee/hexide`, `README.md` at commit `d21b2a7`). That
guideline is a draft, so the rules that bind this repository are restated in
this record, and this record does not change when the guideline does.

### Consequences

A review checks a new edge, a new public item and a new copy of a capability
against decisions 2 to 5, and asks for the stated reason when one departs.
Code is not written for a rule alone: a port is added when two crates need
it, not before.

Enforced by: decision 2: the boundary manifests and `sc-lint-boundary`
([REQ-RUN-0005](requirements.md), [REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md), [REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md)). Decision 4:
[ADR-RUN-0006](architecture.md) and each crate's error requirement.
Decisions 3, 5 and 7: architecture review of each plan and each change; no
tool checks them.

### Related Documents

- [ADR-RUN-0003](architecture.md), [ADR-RUN-0006](architecture.md),
  [ADR-RUN-0025](architecture.md).
- [REQ-RUN-0005](requirements.md).


## ADR-RUN-0024: sc-runtime 0.5.0 public API: traits and crate boundaries

**Status:** Proposed  
**Version:** 0.2.0
**Created:** 2026-12-05  
**Last Updated:** 2026-12-27
**Owner:** pyr  
**Decision Date:** 2026-12-05  

### Context

This is the historical decision. ADR-RUN-0025 amends the `sc-cron` row and the `sc-cron-commands` part of the `sc-runtime`, `sc-transport`, `sc-cron-commands` row. ADR-RUN-0026 amends the `sc-storage` row and the SQLite public surface in the `sc-runtime-db-sqlite` row and the SQLite surface paragraph. REQ-DBSQ-0021 and `docs/api/sc-runtime-db-sqlite.txt` state the delivered SQLite surface. NFR-DBSQ-0001 v0.3.0 governs the benchmark floor in the `sc-runtime-db-sqlite` row. The amending records govern those parts; the SQLite copy obligation remains, as stated in REQ-DBSQ-0023.

Rand, 5 Dec 13:52 to 13:56: "define an API and build to it"; "ADR defining traits and boundaries; nothing else really matters". Public items with no caller and no record add cost (arch-ai ruling 13:55).

**Problem Statement:**

The 0.5.0 crates export items that no consumer calls and that no record names, and nothing stops the export list from growing.

### Decision

1. The public API of each crate is exactly the traits and boundary types listed in this decision. Every other item is `pub(crate)` or private.
2. A public item is listed only when one of these needs it: an intent item D1 to D5 (`docs/plans/phase-g/intent.md`), a record, sc-agent's use of `sc-config`, or code of another sc-runtime crate or of the generated template.
3. Any added, removed or changed public item requires Rand's approval as a new version of this decision.
4. CI compares each crate's `cargo public-api` output with the approved snapshot `docs/api/<crate>.txt` and fails on any difference.

**Boundaries.** One sentence each; signatures are the approved snapshot lines.

| Crate | What it is | Public traits | Boundary types | Allowed sc-* dependencies | Gate |
|---|---|---|---|---|---|
| `sc-storage` | Typed row operations sent to a storage engine. | `StorageRow`, `Storage<T>`, `StorageQuery<T>`, `AtomicStorage`, `TransactionDriver`; feature `blocking`: `BlockingStorage<T>`, `BlockingStorageQuery<T>`, `BlockingAtomicStorage`, `BlockingTransactionDriver` | `StorageError`, the `sc_error::error_codes!` enum (its `RolledBack` variant is a confirmed rollback whose cause is the `sc_error::Error` source; amended 2026-12-27, phase-m, ruling pyr R1), `StorageValue`, `Filter`, `Condition`, `FilterOperator`, `Order`, `TransactionMode`, `validate_key`, `validate_row_type` (sc-cron, sc-runtime-db-sqlite), `RowDescription`, `Transaction`, `TransactionFuture`, `TransactionSpec`, `BlockingTransaction` | none | feature `conformance` is test code |
| `sc-runtime-db-sqlite` | `Storage<T>` ops sent over atm-core's channel to the single-threaded SQLite writer. | `SqliteObservability` | `SharedDb`, `SharedReadPoolConfig`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`, `ReaderLanesMetricsSnapshot`, `ReaderLaneMetricsSnapshot` | `sc-storage` | NFR-DBSQ-0001: at least 140,000 write and 24,000 transaction row writes/s, zero errors (D5) |
| `sc-cron` | Scheduler over `Storage<CronRow>`, with no connection of its own. | `AsyncStore` (sealed: implemented only by `CronStorage` and `BlockingCronStorage`), `ScheduleStore` (feature `blocking`), `CronOperations`, `Clock`, `Job` | `CronStorage`, `BlockingCronStorage` (feature `blocking`), `CronRow`, `Scheduler`, `CronError` and the types in these signatures; module `process` (cron-consumer); `SQLITE_SCHEMA` (template daemon, cron-consumer) | `sc-storage`, `sc-command` | D4 |
| `sc-config` | Layered configuration resolved to JSON with provenance. | `LayerSource` | `Layer` and `ResolvedRow` (in the signatures of `LayerSource::load` and `Resolved::rows`); sc-config-py's import `EnvSource`; the template's `load`; sc-agent's imports: `AppName`, `ConfigError`, `FileSource`, `Layers`, `Resolved`, `Slot`, `Source`, `SourceKind`, `StandardContext`, `StandardLayers`, `ValueSource` | none | sc-agent build |
| `sc-command` | One envelope for REST, MCP and CLI; its failures are `sc_error::Error` (amended 2026-12-27, phase-m, ANC-002, ANC-003: `OpError` and `ErrorKind` are removed). | `IntoMcp`, `observability::CanonicalLog` | `Envelope`, `McpError`, `ENVELOPE_VERSION`, `DISCRIMINANT_CODE`, `SERIALIZATION_CODE` (sc-cron-commands, template); `observability::{event, NoopCanonicalLog, SharedCanonicalLog}` (sc-cron) | none | — |
| `sc-runtime`, `sc-transport`, `sc-cron-commands` | Daemon, transport and cron command adapter used by the generated app. | as called by template code | as called by template code | `sc-runtime`: `sc-transport`, `sc-command`; `sc-cron-commands`: `sc-command`, `sc-cron` | — |

**SQLite surface.** The copied files of `sc-runtime-db-sqlite` are atm-core `08db61f4`'s files after the one mechanical `Atm` to `Storage` identifier rename; the `sc-storage` trait implementations and all other glue are in separate files; CI fails when a copied file differs from the renamed atm-core file. Reading for Rand to confirm: the public surface is `SharedDb` and `SharedReadPoolConfig` implementing the `sc-storage` traits, plus atm-core's `SqliteObservability`, its event types and its reader-lane metrics snapshot types with `Atm`-prefixed names renamed; atm-core's own public types at `08db61f4` are ATM mail, roster and tool-sender stores and are not part of this crate.

### Rationale

Public items with no caller and no record add cost (arch-ai ruling 13:55), so each public item must trace to a named need.

### Consequences

**Positive:**

- The API cannot grow without Rand's approval.

**Negative:**

- Each removed item is a breaking change in 0.5.0 and is listed in the release notes.

### Alternatives Considered

- Keep the current 0.5.0 exports with no snapshot gate: rejected, because it keeps public items with no caller and no record and lets the export list grow unchecked.

## ADR-RUN-0025: Invocation is a general crate; cron is a thin consumer

**Status:** Active  
**Version:** 0.2.0  
**Created:** 2026-12-06  
**Last Updated:** 2026-12-07  
**Owner:** arch-ai  
**Decision Date:** 2026-12-06  

### Context

Activated 2026-12-07, owner ruling (Rand approved the phase-h intent).

Task hooks need invocation without depending on a scheduler. The current cron crates total 11,490 lines, with separate run, failure and environment handling for process, Python and Monty and Monty wired through a cron hook. There are no 0.5 consumers requiring a compatibility layer.

### Decision

Option (c): a general `sc-invoke` crate and a `monty-invoke` crate, a thin `sc-cron`, and no 0.5 compatibility. This amends the sc-cron rows of ADR-RUN-0024 and replaces the earlier hook-environment, cooperative-operation, row-limit and cron command adapter decisions, deleted on 2026-12-06.

Rand's async-only amendment (2026-12-06): sc-invoke, monty-invoke and sc-cron are async only; only sc-storage keeps `sync` and `async` features (ADR-RUN-0026). No realistic caller needs a sync invoker. A sync CLI that runs a Monty script uses upstream's `monty` binary (crate `monty-runtime`, `monty file.py` or `monty -c`) through `ProcessInvoker`, so no sync monty-invoke is needed.

Schedule row limit: `Cron::with_max_schedules(NonZeroU64)` sets an optional limit on schedule rows, with no limit by default. The limit counts every row, enabled and disabled. `add` counts rows with `Tx::count` in the insert's transaction and, at the limit, fails with the error of [REQ-CRON-0005](sc-cron/requirements.md) and writes no row. sc-cron takes the limit as a value and reads no configuration; the generated application sets it from its configuration, default 10.

### Rationale

No 0.5 consumer needs compatibility, and task hooks need invocation without cron.

### Consequences

Task hooks can invoke jobs independently of cron. The generated daemon needs migration to the new interfaces. Existing 0.5 cron rows are not migrated.

### Alternatives Considered

#### Alternative 1: Keep sc-cron and simplify inside

**Description:**

Option (a): keep sc-cron and simplify inside it.

**Why Rejected:**

Task hooks need invocation without cron.

#### Alternative 2: Split with adapters keeping 0.5 wire compatibility

**Description:**

Option (b): split the crate, with adapters keeping 0.5 wire compatibility.

**Why Rejected:**

No 0.5 consumer needs compatibility.

### Related Documents

- Source: [the phase-h PRD](plans/phase-h/sc-cron-split-prd.md), revision 3, sections 2 and 4.
- [REQ-INV-0001 to REQ-INV-0009](sc-invoke/requirements.md), [REQ-MINV-0001 to REQ-MINV-0005](monty-invoke/requirements.md), [REQ-CRON-0101 to REQ-CRON-0112](sc-cron/requirements.md).

