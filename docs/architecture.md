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
[sc-runtime](sc-runtime/architecture.md),
[sc-cron](sc-cron/architecture.md),
[sc-cron-commands](sc-cron-commands/architecture.md) (Phase C target).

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
project. The `0.1.1` target has five independently versioned public release
artifacts (`sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, and
optional `sc-cron`); the workspace also holds the intentionally unpublished
`sc-runtime-db-sqlite` building block. Under the 2026-10-30 timing amendment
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
| Optional reusable scheduler | Rust/Python/Monty cron hooks; schedule rows in an application database (ADR-RUN-0023 decision 5) | this repo, public release artifact | `crates/sc-cron` |
| Storage port and adapters | `Storage<T>` and the schema library; the SQLite adapter (one writer thread, reader pool); the Postgres and MySQL adapter on sqlx (ADR-RUN-0023, ADR-RUN-0024) | this repo | `crates/sc-storage`, `crates/sc-runtime-db-sqlite`, `crates/sc-runtime-db-sqlx` |
| Application layer | operations, routes, MCP tools, CLI commands, stores, schemas | the generated project | rendered from `template/` |
| Generation tooling | options contract, fixtures, driver, wizard | this repo, not published | `wizard/`, `scripts/`, `tests/unit/` |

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
  S --> A[(SQLite through sc-runtime-db-sqlite)]
  S --> B[(Postgres or MySQL through sc-runtime-db-sqlx)]
```

Request path for one operation: the CLI posts `CreateWidget` JSON to
`/ops/widget.create`; the handler calls `service::create_widget(stores,
input)`; the service function reads and writes rows through `Storage<T>` (ADR-RUN-0023 decision 10); the
`Result<Widget, OpError>` becomes an envelope on the way out. An MCP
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
| `sc-config` | none | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types`, `tokio` |
| `sc-config-py` | MUST: `sc-config` with its `yaml` and `toml` cargo features. No workspace crate depends on `sc-config-py` | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-cron-commands` |
| `sc-transport` | none | `sc-config`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types` |
| `sc-command` | none | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-storage`, `sc-runtime-db-sqlx` (ADR-RUN-0023 decision 11; amended 2026-12-02), `sc-observability`, `sc-observability-otlp` |
| `sc-runtime` | MUST: `sc-transport` with its `server` cargo feature, `sc-command` with its `server` cargo feature, and `sc-observability-types` for injected canonical events. The edge `sc-runtime` -> `sc-config` is absent | `sc-runtime-db-sqlite`, `sc-cron`, `sqlx` (cargo tree; not a workspace member), `sc-observability`, `sc-observability-otlp` |
| `sc-runtime-db-sqlite` | MUST: `sc-storage` (ADR-RUN-0023 decision 11; amended 2026-12-02) | `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`, `sc-runtime-db-sqlx`. `sqlx` is absent and is checked with `cargo tree`, because it is not a workspace member |
| `sc-storage` | none (ADR-RUN-0023 decision 11; added 2026-12-02) | every workspace crate, `rusqlite`, `sqlx-core` |
| `sc-runtime-db-sqlx` | MUST: `sc-storage` (ADR-RUN-0023 decision 11; added 2026-12-02) | `sc-runtime-db-sqlite`, `sc-cron`, `sqlx-sqlite` |
| `sc-cron` | MUST: registry `sc-observability-types`; TEMPORARY `sc-command` at the shared workspace version, defaults off/no features, for the contract (ADR-RUN-0017); `sc-storage` (ADR-RUN-0023 decision 11; amended 2026-12-02) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `rusqlite`, `sc-observability`, `sc-observability-otlp`. `sqlx` is absent and is checked with `cargo tree`. These are forbidden as normal edges; the integration tests of `sc-cron` use a dev-dependency on each adapter, which is not a normal edge (ADR-RUN-0023 decision 11) |

`sc-observability-types` is allowed on `sc-command`, `sc-runtime`, and
`sc-cron`; command temporarily owns the contract and runtime/cron construct canonical events from the published values.
The table lists the full forbidden-edge policy. Manifest `forbidden_edges`
list only targets that are workspace members in that crate's lint tree;
crates.io names and other non-member targets are enforced by criterion 5 of
[REQ-RUN-0005](requirements.md) (`cargo tree`). sc-lint 0.8.0 cannot fail a
crates.io edge, so direct-depth cargo-tree checks prove `sc-runtime` and
`sc-cron` link the types crate but not the full logging runtime.
`allowed_dependents` is empty for `sc-config-py`, `sc-runtime`,
`sc-runtime-db-sqlite`, and `sc-cron`; it is `sc-config-py` only for
`sc-config` ([ADR-CFG-0003](sc-config/architecture.md) decision 6), `sc-runtime` for
`sc-transport`, and temporarily `sc-runtime` plus `sc-cron` for `sc-command`
under ADR-RUN-0017. The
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
| ADR-RUN-0002 | Thin template; crates published and named by version | Active |
| ADR-RUN-0003 | Crate dependency graph and the `server` cargo feature | Active |
| ADR-RUN-0004 | `sc-observability` is initialised by the project, not wrapped | Active |
| ADR-RUN-0005 | Lint and `just` infrastructure belong to sc-lint | Active |
| ADR-RUN-0006 | Library errors are typed values; no public panics | Active |
| ADR-RUN-0007 | Async end to end on Tokio; `sc-config` is synchronous | Active |
| ADR-RUN-0008 | Requirements must mean less code; prefer standard designs | Active |
| ADR-RUN-0009 | Daemon-process tests run in a virtual machine; no test daemon | Active |
| ADR-RUN-0010 | Two AppName newtypes; no runtime name | Active |
| ADR-RUN-0011 | No sleep or `block_on` on the hot path; no `Mutex` guard across `.await` | Active |
| ADR-RUN-0012 | Rusqlite writer is its own crate; template stores stay sqlx | Superseded by ADR-RUN-0023 |
| ADR-RUN-0013 | sc-cron is the cron crate; normal crontab strings; app-owned hooks | Active |
| ADR-RUN-0014 | Optional embedder-supplied schedule row limit | Active |
| ADR-RUN-0015 | Benchmark campaigns in a controlled environment | Active |
| ADR-RUN-0016 | Explicit Python and Monty hook environments | Active |
| ADR-RUN-0023 | One storage contract; SQLite writer and sqlx pool as adapters; cron as a consumer | Active |
| ADR-RUN-0024 | One schema version and migration library in the storage port | Active |
| ADR-RUN-0201 | Daemon owns the database; all clients use HTTP | Active |
| ADR-RUN-0202 | One Axum router carries REST, OpenAPI and MCP | Active |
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

**Status:** Active release amendment; source under verification
**Decision Date:** 2026-10-31
**Source:** Owner request and explicit sc-observability correction quoted in the
[release amendment](plans/phase-b/initial-release-observability-shim.md#scope-and-owner-direction).
**Amends:** ADR-RUN-0003/0004/0006/0007; ADR-CMD-0001/0002/0003;
ADR-RT-0001; REQ-RUN-0005/0309/0503/0701/0702; REQ-CMD-0002;
REQ-CRON-0001; REQ-RT-0001; NFR-RUN-0002/0009, NFR-CMD-0001/0002/0003,
NFR-CRON-0001 and NFR-RT-0002/0003, only as specified below.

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

### Removal and compatibility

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
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: the principle was stated by the owner; replacing the command registry with shared service functions is a design recommendation accepted for sprint planning  
**Amends:** SC scaffold ADR-013 (single assembly point / command registry)  

### Context

`sc-runtime` is a `cargo-generate` template plus five published library crates
(`sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`) that together give a
new project a working daemon: an Axum HTTP server, an MCP server (the `rmcp`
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
   `pub async fn create_widget(s: &Stores, input: CreateWidget) -> Result<Widget, OpError>`.
2. The REST handler (`daemon/src/routes.rs`, `#[utoipa::path]` plus an axum
   handler), the MCP tool (`daemon/src/mcp.rs`, rmcp `#[tool]`) and the CLI
   command (`cli` crate, clap derive) MUST each be written with that library's
   own derive or macro. Each MUST only deserialise into the `api-types` struct
   and call the service function (the CLI reaches it over HTTP).
3. `sc_runtime::Daemon::builder()` in `crates/sc-runtime` is the single
   assembly point. It MUST do assembly only, in this order: take the config the
   project already loaded; resolve the instance root and take the
   `<instance-root>/daemon.lock` singleton; call the project's stores closure;
   merge the project's router, the OpenAPI document route, a health route and
   the MCP service if one was given; bind the listener through `sc-transport`
   and serve with graceful shutdown on SIGINT and SIGTERM.
4. The workspace library crates MUST NOT contain a command registry, a proc-macro,
   a code generator, or a public type that wraps or re-exports an Axum, rmcp or
   sqlx type.
5. The project MUST pass the builder an ordinary `utoipa_axum::OpenApiRouter`
   and, optionally, an ordinary rmcp service, each returned from a closure.
6. `Stores` is a plain struct defined by the project. `sc-runtime` MUST NOT
   inspect it; it MUST only hand the value returned by the stores closure to
   the project's routes closure and MCP closure.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)).

The builder method names are `stores`, `routes`, `mcp`, and `run`.
`Daemon::builder` takes `&sc_transport::AppName`. v0.1 binds exactly one
listener. `TransportConfig` is `#[non_exhaustive]` and has no
`additional_endpoints` field ([REQ-RT-0001](sc-runtime/requirements.md)).
There is one `axum::Router`, served on that listener.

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

**Enforced by:** `arch-qa` review of each change against the six points above.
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
- [REQ-RT-0001](sc-runtime/requirements.md): the builder and its fixed step order.
- [REQ-RT-0003](sc-runtime/requirements.md): `Stores` is an opaque generic parameter.
- [REQ-TRN-0002](sc-transport/requirements.md): how `sc-transport` resolves the instance
  root.

---

## ADR-RUN-0002: Thin template; crates published and named by version

**Status:** Active  
**Decision Date:** 2026-09-19  
**Amended:** 2026-10-24 (sprint a-7), points 7–9, the publish and release contract  
**Source:** sc-runtime design, 2026-09-19: independent crates stated by the owner; one repository with crates.io versions is a design recommendation accepted for sprint planning. Replaces an earlier scaffold plan of path dependencies extracted later. The review check in point 6 is decided in this document. Points 7–9 are decided in sprint a-7  

### Context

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
6. Placement rule for new code: code that should improve across all projects
   MUST go in a crate; code a project will want to edit MUST go in the
   template. Check, decided in this document: a change that adds Rust code
   under `template/` other than the example operation, the wiring of routes,
   MCP tools, CLI commands and stores, or configuration MUST state in its
   sprint document why that code cannot live in a crate.
7. `install.py` from the pinned sc-publish kit is the only owner of release
   workflows. The authored release inputs are `release/sc-publish-pin.toml`,
   `release/sc-publish-consumer-input.json`, and
   `docs/development/sc-publish.md`. `install.py` writes
   `.github/workflows/release*.yml` and the kit release scripts. Those
   outputs are generated files and MUST NOT be hand-edited.
8. Hand-authored publish workflows are forbidden, including a hand-authored
   `.github/workflows/crates-publish.yml`. A workflow of that name is
   allowed only as byte-for-byte `install.py` output.
9. The GitHub Release for tag `v0.1.0` MUST include a workspace source
   archive named `sc-runtime-{version}-source.tar.gz`. The kit produces that
   archive from the linux `release_targets` row (`x86_64-unknown-linux-gnu`,
   `ubuntu-latest`, `tar.gz`). `release_binaries` stays empty. Phase A ships
   no release binaries.

**OPEN:** point 3's same-commit testing needs a generated project to resolve
the four crates from the checked-out `crates/` directory and not from
crates.io. Who writes the `[patch.crates-io]` entry that does this (a template
option, the driver `scripts/new_project.py`, or the CI workflow) is undecided
([REQ-RUN-0003](requirements.md)). The release run of the fixture matrix
resolves the crates from crates.io ([REQ-RUN-0702](requirements.md)), so that
run tests the published versions and not the same commit.

### Consequences

Generated projects pick up fixes with `cargo update`. The template stays
small, which keeps the fixture matrix (one generated project per answers
fixture) cheap to run. Publishing becomes part of every release, and each
crate's public API is a semver contract from `v0.1.0`. Any crate can move to
its own repository later without an API change. The `v0.1.0` GitHub Release
carries the workspace source archive from point 9 and no release binaries.
Release workflow files stay kit output.

### Alternatives Considered

- Path dependencies copied into each generated project, extracted later.
  Rejected because copied code can never be upgraded.
- One monolithic `sc-runtime` crate. Rejected because config loading, the
  transport and the response envelope are useful to programs that are not
  sc-runtime daemons, and a CLI would have to link the daemon's dependencies.
- One repository per crate from day one. Rejected because a change that
  touches a crate and the template together could no longer be made and
  tested in one commit.

### Implementation

**Enforced by:** `req-qa` on [REQ-RUN-0001](requirements.md) (points 1 and 3: four crates
under `crates/` in one workspace, `template/` outside it); `req-qa` on
[REQ-RUN-0002](requirements.md) (point 2: each crate builds, tests and publishes on its
own); `req-qa` on [REQ-RUN-0003](requirements.md) (points 4 and 5: rendered `Cargo.toml`
files contain version requirements and no `path =` entry for these crates);
the fixture matrix ([REQ-RUN-0701](requirements.md)), which generates and tests a project
per fixture on every change; `arch-qa` review of the sprint document for
point 6. Points 7–9 are the sprint a-7 amendment: `install.py` output under
`.github/workflows/release*.yml`, an empty `release_binaries` array, and the
linux `release_targets` row in `release/sc-publish-consumer-input.json`.

### Related Documents

- [REQ-RUN-0001](requirements.md): one repository, one workspace, four crates, `template/`
  outside the workspace.
- [REQ-RUN-0002](requirements.md): each crate builds, tests and publishes on its own.
- [REQ-RUN-0003](requirements.md): generated projects name the crates by version, never by
  path.
- [REQ-RUN-0702](requirements.md): the `v0.1.0` release publishes the crates.

---

### Phase C shared-version release policy (owner correction, 2026-11-04)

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


## ADR-RUN-0003: Crate dependency graph and the `server` cargo feature

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: independent crates stated by the owner; the `server` feature is stated in the design's repository layout. That the feature is off by default, the forbidden-edge lists, the testing rule in point 7 and the build-selection scope in point 8 are decided in this document  

### Context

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
   | `sc-config` | none | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types`, `tokio` |
   | `sc-config-py` | MUST: `sc-config` with its `yaml` and `toml` cargo features. No workspace crate depends on `sc-config-py` | `sc-transport`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-cron-commands` |
   | `sc-transport` | none | `sc-config`, `sc-command`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-observability`, `sc-observability-otlp`, `sc-observability-types` |
   | `sc-command` | none | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-cron`, `sc-storage`, `sc-runtime-db-sqlx` (ADR-RUN-0023 decision 11; amended 2026-12-02), `sc-observability`, `sc-observability-otlp` |
   | `sc-runtime` | MUST: `sc-transport` with its `server` cargo feature, `sc-command` with its `server` cargo feature, and `sc-observability-types` for injected canonical events. The edge `sc-runtime` -> `sc-config` is absent | `sc-runtime-db-sqlite`, `sc-cron`, `sqlx` (cargo tree; not a workspace member), `sc-observability`, `sc-observability-otlp` |
   | `sc-runtime-db-sqlite` | MUST: `sc-storage` (ADR-RUN-0023 decision 11; amended 2026-12-02) | `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`, `sc-runtime-db-sqlx`. `sqlx` is absent and is checked with `cargo tree`, because it is not a workspace member |
   | `sc-storage` | none (ADR-RUN-0023 decision 11; added 2026-12-02) | every workspace crate, `rusqlite`, `sqlx-core` |
   | `sc-runtime-db-sqlx` | MUST: `sc-storage` (ADR-RUN-0023 decision 11; added 2026-12-02) | `sc-runtime-db-sqlite`, `sc-cron`, `sqlx-sqlite` |
   | `sc-cron` | MUST: registry `sc-observability-types`; TEMPORARY `sc-command` at the shared workspace version, defaults off/no features, for the contract (ADR-RUN-0017); `sc-storage` (ADR-RUN-0023 decision 11; amended 2026-12-02) | `sc-config`, `sc-transport`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `rusqlite`, `sc-observability`, `sc-observability-otlp`. `sqlx` is absent and is checked with `cargo tree`. These are forbidden as normal edges; the integration tests of `sc-cron` use a dev-dependency on each adapter, which is not a normal edge (ADR-RUN-0023 decision 11) |

`sc-observability-types` is allowed on `sc-command`, `sc-runtime`, and
`sc-cron`; command temporarily owns the contract and runtime/cron construct canonical events from the published values.
The table lists the full forbidden-edge policy. Manifest `forbidden_edges`
list only workspace-member targets in that lint tree; crates.io names use
criterion 5 `cargo tree` checks (see sprint a-1 evidence). sc-lint 0.8.0
cannot fail a crates.io edge, so direct-depth cargo-tree checks prove that
`sc-runtime` and `sc-cron` contain the types crate but not the full runtime.
`allowed_dependents` is empty for `sc-config-py`, `sc-runtime`,
`sc-runtime-db-sqlite`, and `sc-cron`; it is `sc-config-py` only for
`sc-config` ([ADR-CFG-0003](sc-config/architecture.md) decision 6), `sc-runtime` for
`sc-transport`, and temporarily `sc-runtime` plus `sc-cron` for `sc-command`
under ADR-RUN-0017. The
edge `sc-runtime` -> `sc-config` is absent. It is not an `allowed_dependents`
entry. `boundaries/sc-runtime/sc-runtime.toml` lists it under `forbidden_edges`.

2. `sc-config`, `sc-transport` and `sc-command` MUST NOT depend on one
   another, because each must be usable without the others. `sc-runtime` MUST
   be the only assembly crate depending on the other three; the sole temporary
   exception is cron -> command under ADR-RUN-0017.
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

Sprint a-1 measured both selections on `examples/spike` and closed this
question. `cargo build -p cli` is the normative selection measured on that
spike. The generated package name is now `<project>-cli`
([NFR-RUN-0001](requirements.md)). Amended 2026-10-25. A workspace-wide
build is exempt from the property in point 8. Splitting `sc-transport` and
`sc-command` into client and server crates is rejected for v0.1. a-6 owns
the generated-project check `cargo tree -p cli -e normal`. a-5 does not run
that command. The measurement is the sprint a-1 evidence record.

### Consequences

A CLI built with `cargo build -p cli` depends on the default builds of
`sc-transport` and `sc-command` and links none of axum, rmcp or sqlx. A
workspace-wide build is exempt. The client/server crate split is rejected
for v0.1.

A shared concept cannot be shared by adding an edge between two standalone
crates. `TransportError::DaemonNotRunning` is owned by
[ADR-TRN-0003](sc-transport/architecture.md). The `OpError` wire form is
owned by [ADR-CMD-0001](sc-command/architecture.md). The Phase A decision
for the daemon-not-running code is point 5 of
[ADR-RUN-0004](architecture.md). This ADR does not restate those field
types.

`sc-lint-boundary` cannot express "axum only with `server`": its manifest
format has no cargo-feature key. Feature-conditional dependencies are checked
with `cargo tree`, and wrapper-type rules by `arch-qa` review.

### Alternatives Considered

- Splitting each of the two crates into a `-client` and a `-server` crate.
  Rejected for v0.1. It doubles the crates to publish and version. Sprint a-1
  measured workspace unification and the normative selection stays
  `cargo build -p cli`, with workspace-wide builds exempt.
- Letting `sc-command` depend on `sc-transport` so they can share the
  daemon-not-running error. Rejected because neither crate would then be
  usable alone.

### Implementation

**Enforced by:** the boundary manifests `boundaries/<crate>/*.toml`, checked
by `sc-lint-boundary` through `just lint`, for the inter-crate edges and
forbidden edges of point 1 and for each crate's public facade list, and for
nothing else. The manifest format, observed in the sc-lint repository, is
TOML with `boundary_id`, `owner_package`, `[public] facade`,
`[implementation]`, `[composition] roots`, `[dependencies]` holding
`allowed_dependents`, `allowed_dependencies` and
`forbidden_edges = ["a -> b"]`, and `[references]`; it has no cargo-feature
key. Feature-conditional dependencies (point 4) are enforced by `cargo tree`
checks of this form, owned by [NFR-TRN-0001](sc-transport/requirements.md) and
[NFR-CMD-0001](sc-command/requirements.md):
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
  `sc-transport`; axum only behind `server`.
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
**Decision Date:** 2026-09-19  
**Amends:** ADR-TRN-0003 (Phase A `DaemonNotRunning` field inventory)  
**Source:** sc-runtime design, 2026-09-19: stated by the owner  

### Context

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
3. `sc-observability-types` is allowed on `sc-command`, `sc-runtime`, and
   `sc-cron`. Runtime and cron use only the command-owned
   `CanonicalLog`/`SharedCanonicalLog` port and canonical published event types; error remediation stays on `sc-command`.
   It is not allowed on `sc-config` or `sc-transport`. The logging runtime
   and OTel export stay forbidden on all library crates.
4. The generated `daemon/src/main.rs` MUST, in this order: load config with
   `sc-config`; initialise `sc-observability` directly with plain values
   taken from that config; then call `sc_runtime::Daemon::builder()`.
   Initial release uses real registry `=1.5.0` logger/types and the private
   inline adapter under ADR-RUN-0017; future upstream cleanup removes it.
5. `TransportError::DaemonNotRunning` is owned by
   [ADR-TRN-0003](sc-transport/architecture.md). It carries
   `code: &'static str` (`DAEMON.NOT_RUNNING`) plus the endpoint and the
   cause. It does not carry `sc_observability_types::ErrorCode` or
   `Remediation` on the transport error. Sprint a-4's `sc-command` publishes
   a constructor from that code plus endpoint and cause into the `OpError`
   wire form (including `ErrorCode` and `suggested_action`) without adding
   a dependency from `sc-command` to `sc-transport`. a-6's generated CLI calls
   that constructor. The `OpError` wire form stays owned by
   [ADR-CMD-0001](sc-command/architecture.md). This ADR does not restate the
   rest of those field types. a-3 consumes this decision and does not add
   `sc-observability-types` to `sc-transport`.

### Consequences

`sc-config` has no observability dependency and can be used in any Rust
program. A project chooses its own log sinks and adds the OTel export crate
itself if it wants export.

Library lifecycle events use direct injected `LogEvent` emission; no
`tracing` bridge into `sc-observability` is assumed or added.

### Alternatives Considered

- `sc-runtime` (or `sc-config`) initialising `sc-observability` for the
  project. Rejected because it makes the library crates depend on the
  observability stack and removes the project's control over sinks.
- A logging facade defined inside these crates. Rejected because it is a
  wrapper this repository would maintain over a crate that is already the
  standard.

### Implementation

**Enforced by:** `forbidden_edges` entries for `sc-observability` and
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
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: the shared `just` system and the inverted sc-lint hand-off stated by the owner. Sprint a-1 retired the placeholder `Justfile` and the prototype-handoff order and recorded the historical sc-lint 0.8.0 consumer install. The active consumer contract is the sc-lint version [REQ-RUN-0307](requirements.md) states. Point 6 (boundary manifests and `sc-lint-boundary` for this repository's own crates) is decided in this document

### Context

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
   adapter-drift tooling, or `just` modules. The narrow fresh-install exception
   below permits configuration-derived application boundary inventory and
   the three REQ-RUN-0307 analyzer invocation declarations only. `sc-lint.toml` is the
   consumer pin. It is not a hand-written clippy, rustfmt, deny, or
   `boundaries/` policy.
2. This repository MUST NOT build surface-snapshot or adapter-drift tooling.
3. A generated project gets its `just` and lint install from sc-lint.
   The install command is `sc-lint init --just`. The template commits
   `template/sc-lint.toml`, with the `minimum_version` that
   [REQ-RUN-0307](requirements.md) states, and
   `template/.sc-lint/bootstrap.py`.
4. The public recipes are `setup`, `lint`, `test`, and `upgrade`. The
   consumer-owned recipe `db-prepare` MUST survive repeated `sc-lint init`.
   Amended 2026-12-02: the template ships no `db-prepare` recipe ([ADR-RUN-0023](architecture.md) decision 10); the rule covers a recipe the consumer adds.
   SDK custom profiles and edits to external boundary policies MUST also
   survive repeated native initialization and the public setup/upgrade flow.
   a-6 owns the generated consumer install.
5. The placeholder `Justfile` and the prototype-handoff order are retired.
   There is no step that generates prototype repositories so the sc-lint team
   can build an install from them, and no later deletion of a placeholder
   `Justfile`.
6. Decided in this document; the sc-runtime design does not state it: this
   repository's own crates MUST be linted by the standard sc-lint setup,
   including `sc-lint-boundary`, through `just lint`. `sc-lint-boundary`
   enforces inter-crate edges and each crate's public facade list only
   ([REQ-RUN-0005](requirements.md)). The single-crate command and its exit
   codes are in the sprint a-1 evidence record.

### Consequences

When sc-lint's rules or the standard `just` system change, generated projects
pick that up from `sc-lint init` and nothing in this repository's hand-written
lint policy changes, because the template does not carry one. The consumer
pin is `template/sc-lint.toml`. `db-prepare` is consumer-owned and survives
a later init. (Amended 2026-12-02: the template ships no `db-prepare` recipe, [ADR-RUN-0023](architecture.md) decision 10; this covers a recipe the consumer adds.) a-6 owns the generated install.

### Alternatives Considered

- Snapshot files of `openapi.json`, MCP `tools/list` and the clap command
  model kept in this repository to detect drift. Rejected because it is custom
  tooling for a lint concern that sc-lint owns.
- Lint configuration and `just` modules rendered by the template. Rejected
  because a rendered copy cannot be upgraded when sc-lint's rules change.

### Implementation

**Enforced by:** [NFR-RUN-0006](requirements.md), checked by inspecting the contents of
`template/` for lint configuration, boundary rules and `just` modules;
`req-qa` on [REQ-RUN-0307](requirements.md) (the sc-lint consumer install); `req-qa` on
[REQ-RUN-0005](requirements.md) for point 6.

### Related Documents

- [REQ-RUN-0307](requirements.md): sc-lint consumer install, its minimum version and its recipe names.
- [NFR-RUN-0006](requirements.md): the template carries no lint knowledge.
- [REQ-RUN-0004](requirements.md): this repository's own `just lint`, `just test` and
  `just new <dest>`.
- [REQ-RUN-0005](requirements.md): boundary manifests for this repository's crates.
- [REQ-RUN-0401](requirements.md): `answers.schema.json` is the versioned contract sc-lint
  consumes.
- [ADR-RUN-0401](architecture.md): the generation pipeline. The consumer install
  is `sc-lint init --just`, owned by a-6, not a prototype handoff.

---

### Phase C fresh-install qualification (2026-11-04)

The generated consumer needs its own default boundary policy: derive one active
record per selected application crate, with outgoing `allowed_dependencies`
and incoming `allowed_dependents` restricted to actual selected direct edges
from ADR-RUN-0303. Include api-types/service/daemon/CLI and only selected store
and MCP components; never list absent optional owners or permissions. The
policy is consumer-owned after setup; subsequent setup/upgrade and repeated
`sc-lint init --just` must preserve its edits, `db-prepare`, all three analyzer
entries, and ordinary/default/full execution. (Amended 2026-12-02: the template ships no `db-prepare` recipe, [ADR-RUN-0023](architecture.md) decision 10; this covers a recipe the consumer adds.) This exception supplies missing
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

**Historical 0.8.4 qualification:** the released binary rejected subsequent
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

**Released 0.8.6 repeat-init qualification:** the published
`sc-lint_0.8.6_aarch64-apple-darwin.tar.gz` archive passed its published
SHA-256. In an isolated consumer using the actual SDK profiles from
`template/sc-lint.toml`, an `extra-db-prepare` recipe, and an edited external
boundary policy, two native `sc-lint init --just` runs exited 0. Both runs
reported the customized files as preserved, and SHA-256 snapshots of the
configuration, Justfile, and policy were unchanged.

## ADR-RUN-0006: Library errors are typed values; no public panics

**2026-10-31 bounded amendment:** [ADR-RUN-0017](#adr-run-0017-initial-release-observability-shim)
records the fixed-literal Noop invariant, foreign EventError signature and
application-only try_log unwind dispositions; all other panic/error rules below apply.

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: stated by the owner for `sc-config` only. Extending the rule to `sc-transport`, `sc-command` and `sc-runtime`, the one-enum-per-crate rule and the banned-construct list are decided in this document  

### Context

`sc-config` has a stated base requirement: every public method returns a
discriminated union (in Rust, `Result<T, ConfigError>` with a typed error
enum) and nothing panics. The same reasoning applies to all four crates: they
run inside long-lived daemons, where a panic is an outage, and inside CLIs
driven by agents, where a panic is a failure no caller can parse.

Two public signatures in `sc-command` are dictated by third-party libraries
and cannot name an sc-runtime error enum: an rmcp `#[tool]` function must
return `Result<CallToolResult, McpError>`, and axum's `IntoResponse`
conversion cannot fail.

### Decision

The owner of the error rule and of the panic rule is
[NFR-RUN-0009](requirements.md); this ADR records the decision behind it.

1. Every fallible public function in `sc-config`, `sc-transport`, `sc-command`
   and `sc-runtime` MUST return `Result<T, E>` for the errors the crate itself
   originates, where `E` is that crate's one typed error enum: `ConfigError`
   in `sc-config`, `TransportError` in `sc-transport`, `RuntimeError` in
   `sc-runtime`. The design states this for `sc-config`; for the other crates
   it is decided in this document.
2. Recorded exception: `sc_command::IntoMcp::into_mcp` returns
   `Result<CallToolResult, McpError>`, where `McpError` is rmcp's error type,
   and the `sc-command` conversion of `Envelope<T>` into an axum response
   (`IntoResponse`) is infallible. Those signatures are dictated by rmcp and
   axum. Point 1 does not apply to them.
3. No public function in those crates may panic on caller input or on
   environment state. None of `unwrap`, `expect`, `panic!`, `unreachable!`,
   `todo!`, `unimplemented!`, panicking `[]` indexing may be reachable from a
   public function. There is no allowance for an exception justified by a
   code comment.
4. Public APIs MUST NOT return opaque errors such as `anyhow::Error` or
   `Box<dyn Error>`.
5. An error returned by a service function that crosses a process boundary
   MUST be an `OpError` inside the response envelope
   `{version, ok, data, error}`. `OpError` has the fields `kind`, `code`,
   `message`, `details` and `suggested_action`; `code` is a stable string such
   as `DAEMON.NOT_RUNNING`. The exact JSON keys, and whether an empty
   `details` or `suggested_action` is written as `null` or omitted, are
   defined by [REQ-CMD-0002](sc-command/requirements.md).

**OPEN:** whether `sc-command` needs an error enum of its own, and its name if
so, is undecided. Its only fallible public function known today is
`into_mcp`, which is covered by point 2.

**OPEN:** whether a response the framework produces before or outside a
service function is an envelope is undecided: an axum response for an unknown
route, an axum rejection of a request body, an rmcp protocol error. The owner
of this question is [REQ-RUN-0203](requirements.md). Point 5 makes no claim about those
responses.

### Consequences

Callers can branch on error variants. The generated `daemon/src/main.rs`
returns `ExitCode` and turns config and runtime errors into exit codes and
messages. `sc-config`, `sc-transport` and `sc-runtime` each carry a small
error enum and a test per variant.

### Alternatives Considered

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

**Enforced by:** `req-qa` on [NFR-RUN-0009](requirements.md), which owns the rule and its
criteria; the per-crate NFRs listed below, which reference it and add only
crate-specific strictness; `rust-best-practices-agent` review for the banned
constructs of point 3 reachable from public functions.

### Related Documents

- [NFR-RUN-0009](requirements.md): owner of the error rule and the panic rule, including the
  `into_mcp` exception.
- [NFR-CFG-0001](sc-config/requirements.md): every fallible `sc-config` function returns
  `Result<T, ConfigError>`.
- [NFR-TRN-0004](sc-transport/requirements.md): `sc-transport` errors are `TransportError`
  values.
- [NFR-CMD-0003](sc-command/requirements.md): no public `sc-command` function panics; the
  `into_mcp` signature.
- [NFR-RT-0004](sc-runtime/requirements.md): `sc-runtime` errors are `RuntimeError` values.
- [REQ-CMD-0002](sc-command/requirements.md): the `OpError` type and its JSON keys.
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
   the storage call, which awaits `Storage<T>` (amended 2026-12-02,
   [ADR-RUN-0023](architecture.md) decision 10).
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
facade. The SQLite write actor is `sc-runtime-db-sqlite`
([ADR-RUN-0023](architecture.md); amended 2026-12-02, earlier source ADR-RUN-0012). A reviewer may reject an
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
**Decision Date:** 2026-10-24  
**Source:** sprint a-1, recorded before a-2, a-3, or a-5 freezes a facade. ADR-RUN-0006 stays the typed-error rule and does not carry this decision  

### Context

Configuration and the client wire each need a validated application name.
`sc-runtime` already depends on `sc-transport`, so a third newtype inside
`sc-runtime` would duplicate the predicate and add a fallible conversion that
is not a boundary.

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
   length 1 through 64 bytes. Rejection uses that crate's own error with code
   `APP.INVALID_NAME`. Display is `as_str` or `AsRef<str>`. There is no
   `Deref`.
5. The only enumeration of accept and reject strings is
   `tests/fixtures/app-name-vectors.json`. This ADR does not paste those
   strings. The file is not packaged in any crate. Generation tooling uses
   the project-name `pattern` on `wizard/answers.schema.json` and does not
   re-implement the predicate. a-2, a-3, and a-6 tests load the file. a-5
   does not construct a runtime name.

### Consequences

a-2 does not freeze `sc_config::AppName` until this ADR is Active. a-3 uses
`sc_transport::AppName` for `resolve_endpoint`, `instance_root`, and
`Daemon::builder`. A third runtime newtype is rejected: `sc-runtime` already
depends on `sc-transport`.

### Alternatives Considered

- A third `sc_runtime::AppName`, with a fallible conversion from the transport
  type inside `run`. Rejected. The duplicate predicate is not a boundary.
- One shared `AppName` in a fifth crate. Rejected. The two identities stay
  crate-local.

### Implementation

**Enforced by:** a-2, a-3, and a-6 tests that load
`tests/fixtures/app-name-vectors.json` and do not embed a second list.
`arch-qa` review that `sc-runtime` has no `AppName` type and does not convert
inside `run`.

### Related Documents

- [ADR-RUN-0006](architecture.md): typed library errors. Unchanged by this ADR.
- `tests/fixtures/app-name-vectors.json`: the only accept and reject enumeration.

---


## ADR-RUN-0201: Daemon owns the database; all clients use HTTP

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: stated by the owner and carried unchanged from the earlier SC scaffold decisions. The non-zero exit in point 5 is decided in this document  
**Carries:** SC scaffold ADR-014 (daemon always running)  
Amended by: [ADR-RUN-0205](architecture.md) for the paragraph that binds exactly one listener: the daemon binds every resolved endpoint.  

### Context

A generated project has a daemon process and a CLI. A CLI that opens the
database itself when no daemon is running is convenient, but it creates a
second writer to a SQLite file (SQLite allows one writer at a time), a second
code path to SQL, and behaviour that differs depending on whether a daemon
happens to be up.

### Decision

1. The daemon MUST be the only process that opens the local database.
2. The daemon MUST hold a hard singleton: an OS exclusive lock, taken with the
   `fd-lock` crate by `sc-runtime`, on the file `<instance-root>/daemon.lock`,
   held for the life of the process.
3. Every client (the project's own CLI, a frontend, an MCP client) MUST reach
   the daemon over HTTP. The listener is a Unix domain socket at
   `<instance-root>/daemon.sock` by default on macOS and Linux, and TCP on
   `127.0.0.1` by default on Windows.
4. The CLI MUST NOT have a direct-database mode and MUST NOT link sqlx.
5. When the daemon is unreachable, the CLI MUST report the typed error with
   code `DAEMON.NOT_RUNNING` and
   `suggested_action: "run <app> daemon start"` (a plain JSON string), and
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

### Consequences

There is one code path to SQL and one writer of the local store. Every CLI
command needs a running daemon, so the error for its absence is typed and
carries a suggested action that a person or an agent can follow.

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

**Enforced by:** [NFR-RUN-0001](requirements.md) (for the generated `cli` crate,
`cargo tree -p cli -e normal --prefix none` prints no line beginning with
`sqlx `, so the CLI cannot open a database); the tests of
[REQ-RUN-0202](requirements.md): a unit test of the CLI's rendering of
`DaemonNotRunning`, and an isolated-machine run of the report-only CLI with
no daemon, each asserting the code `DAEMON.NOT_RUNNING`,
the suggested action and a non-zero exit; the two-daemon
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
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: MCP inside the daemon over HTTP, same binary and same port, stated by the owner; rmcp over `mcpkit-axum`, stateless mode, `utoipa` with `utoipa-axum`, and the rmcp minor pin are design recommendations accepted for sprint planning. The two facts the design marks as unverified are held separately in ADR-RUN-0203. The manifest grep in Enforced by is decided in this document  

### Context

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
2. REST routes and the `openapi.json` document MUST come from a
   `utoipa_axum::OpenApiRouter` populated with the `routes!` macro, so one
   registration yields both the router and the spec.
3. MCP tools MUST be defined with rmcp `#[tool]` and `#[tool_router]`.
4. The MCP tools MUST be served by rmcp's `StreamableHttpService` in stateless
   mode, mounted with `nest_service("/mcp", ...)` on that router.
5. Every manifest that names rmcp MUST pin it to a minor version.
6. `mcpkit-axum` and `aide` MUST NOT be used.
7. If an unverified fact of [ADR-RUN-0203](architecture.md) turns out false, the
   library versions change, or the way the input struct is declared changes.
   Points 1 to 6 do not change.

The OpenAPI document route is `GET /openapi.json`. The health route is
`GET /health`, status 200, body the `sc_command` success envelope with data
`{ "status": "ok" }`. Those paths are reserved: a project router that already
defines them, or `/mcp` when `.mcp(...)` was called, makes `run()` return
`RuntimeError` with code `RUNTIME.ROUTE_CONFLICT` instead of panicking in axum.

### Consequences

Stateless mode means the template carries no MCP session store, and
`sc-runtime` adds no session state of its own. MCP clients that only speak
stdio are out of scope for v0.1.

Other Active ADRs and requirements may depend on this shape: the builder
takes an ordinary `OpenApiRouter` and an ordinary rmcp service
([ADR-RUN-0001](architecture.md)), and `sc-command` converts an envelope into
an rmcp `CallToolResult`.

### Alternatives Considered

- `mcpkit-axum` as the MCP server library. Evaluated and rejected in favour of
  `rmcp`, the official Rust MCP SDK, which provides Streamable HTTP as a Tower
  service.
- `aide` for OpenAPI generation. Rejected in favour of `utoipa` with
  `utoipa-axum`, whose `OpenApiRouter` yields the router and the spec from one
  registration.
- A separate MCP process or port. Rejected because MCP is required to be part
  of the daemon: same binary, same port, same service functions.
- A stateful MCP session mode. Rejected because it would put a session store
  into the template.

### Implementation

**Enforced by:** the fixture matrix ([REQ-RUN-0701](requirements.md)), which generates a
project per answers fixture and runs `just lint` and `just test` in it, so a
breaking rmcp, utoipa-axum or axum bump fails CI; the example test and the
stateless-mode criterion of [REQ-RUN-0302](requirements.md) (a `tools/call` sent with no
prior `initialize` and no session header succeeds); the one-listener test of
[REQ-RUN-0205](requirements.md); for point 5, the grep of [NFR-RUN-0007](requirements.md); for point 6
(check decided in this document),
`grep -rnE 'mcpkit|aide' --include=Cargo.toml crates template` prints
nothing.

### Related Documents

- [ADR-RUN-0203](architecture.md): the two unverified facts and the version pins.
- [REQ-RUN-0205](requirements.md): project routes, `openapi.json`, a health route and `/mcp`
  on one listener.
- [REQ-RUN-0302](requirements.md): the template's MCP service is stateless and the template
  has no session store.
- [REQ-RT-0004](sc-runtime/requirements.md): what `sc-runtime` mounts on the router; it adds
  no session state.
- [NFR-RUN-0007](requirements.md): rmcp is pinned to a minor version in every manifest.

---

## ADR-RUN-0203: Library versions on one router; one struct for both schemas

**Phase C planned amendment, owned by c-1:** the optional standard-cron DTO is
defined once in sc-cron-commands, and api-types/projections import that owned
type. Its independent optional schema feature implements JsonSchema/ToSchema
on the same request/response family using the existing probe's frozen schemars
and Utoipa identities. Adapter/schema also selects command/schema: the canonical
Envelope<T>/OpError/ErrorKind owners supply schema traits matching their custom
wire serialization, with no wire changes, copied wrapper models or orphan
implementations. C-1 commits compileable declarations and schema manifest/
boundary baseline before c-3/c-6; c-3 enables schema on selected daemon/service
edges and compiles real Parameters<CronRequest>/typed Utoipa projections against
the executor double. C-6 preserves the contract; c-4 verifies actual tools/list
and OpenAPI schema consistency. CLI/default graphs remain schema/server-free
through this adapter edge. This extends the one-struct decision's ownership
for the shared library type; it does not authorize duplicate DTOs or generic
schemas in place of the typed library-native projections.

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: both facts are marked by the design as unverified and to be confirmed by the spike before anything relies on them. Split out of ADR-RUN-0202 and ADR-RUN-0302 so that those two hold only accepted decisions  
**Acceptance:** made Active, or amended, by sprint a-1

### Phase C frozen runtime matrix (queried 2026-11-04)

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


### Alternatives Considered

- Treating the two facts as true and planning on them. Rejected because they
  fix the dependency versions of four crates and the derive list of every
  `api-types` struct, so a wrong guess is rework everywhere.
- Separate request structs per surface from the start, avoiding fact 2.
  Rejected as the default because duplicate structs drift
  ([ADR-RUN-0302](architecture.md)); it remains the fallback if row 2 is
  false.

### Implementation

**Enforced by:** before acceptance, the spike `examples/spike` built in sprint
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

## ADR-RUN-0205: The daemon serves one router on every resolved endpoint

**Status:** Proposed  
**Version:** 1.0.0  
**Decision Date:** 2026-12-02  
Source: the transport-dual design, approved by the owner on 2026-12-02; the owner accepted on 2026-12-03 that this ADR amends the one-listener decisions  
Amends: [ADR-RUN-0201](architecture.md) (one listener), [ADR-TRN-0002](sc-transport/architecture.md) decisions 2, 7 and 10, [ADR-RT-0001](sc-runtime/architecture.md), [ADR-RT-0004](sc-runtime/architecture.md), [ADR-RT-0005](sc-runtime/architecture.md)  

### Context

A daemon built with `sc_runtime::Daemon::builder()` binds one endpoint and
runs one `axum::serve`. ADR-RUN-0201, ADR-TRN-0002 decisions 2, 7 and 10,
ADR-RT-0001, ADR-RT-0004 and ADR-RT-0005 each state that exactly one listener
is bound, and ADR-TRN-0002 closes the dual-bind question. A project needs the
same daemon reachable on a Unix domain socket by its local CLI and on TCP by a
browser frontend at the same time. The forces are: the singleton lock must
still guard the instance root whatever endpoints a daemon asks for; a partly
bound daemon must not be left running; one shutdown signal must stop every
listener; the CLI and the daemon must still resolve endpoints with one shared
resolver; and an existing caller that passes one `--endpoint` must see no
change in behaviour.

### Decision

1. `run()` resolves an ordered, non-empty list of endpoints and binds every
   endpoint in that list. Each listener runs its own `axum::serve` over the
   same `Router`. The listeners share one gate, one drain watch and one
   `RequestMetrics`.
2. Bind is all or nothing. If binding endpoint N fails, the listeners for
   endpoints 0 to N-1 are dropped before the error is returned.
3. Endpoint resolution completes before the lock is taken. The start-up order
   of ADR-RT-0001 is unchanged: one `daemon.lock` per instance root is taken
   before any bind and is released only after every listener and cleanup has
   been dropped. A second daemon fails on the lock whatever endpoints it asks
   for.
4. Drain is fail-fast. One signal drains all listeners under one deadline.
   If one listener fails while serving, all listeners shut down and that
   error is returned. Every UDS path is unlinked before cleanup runs.
5. `run_with_cleanup_and_bound` takes `FBound: FnOnce(&[Endpoint])`
   (previously `FnOnce(Endpoint)`). `on_bound(&[Endpoint])` is called once,
   after every bind has succeeded.
6. `DaemonConfig.endpoint_flag: Option<String>` becomes
   `DaemonConfig.endpoint_flags: Vec<String>`. `--endpoint` is repeatable.
7. `TransportConfig` adds `#[serde(default)] pub endpoints: Vec<String>`.
   Setting both `endpoint` and `endpoints` is an error. A single
   `endpoint = "X"` is still accepted.
8. `sc-transport` adds
   `resolve_endpoints(app, flags: &[&OsStr], env, config) -> Result<Vec<Endpoint>, TransportError>`.
   The precedence order is unchanged (flags, then env, then config, then the
   platform default), and the first source that is present supplies the whole
   list. A duplicate endpoint is the new error `TRANSPORT.DUPLICATE_ENDPOINT`.
   `SC_ENDPOINT` accepts a comma-separated list, and a UDS path containing a
   comma is rejected. `resolve_endpoint` stays as a wrapper that returns the
   first endpoint of that list.
9. With no endpoint set, the daemon runs one platform-default listener. It
   never adds a TCP listener on its own.

### Rationale

All-or-nothing bind and fail-fast drain leave the daemon in one of two
states: serving on every endpoint the configuration names, or stopped with
its listeners dropped and its lock free to be taken again. Resolving every
endpoint before the lock keeps the ADR-RT-0001 property that an invalid
endpoint takes no lock and opens no store. Keeping `resolve_endpoint` and the
single `endpoint` key means an existing one-endpoint caller changes nothing.

### Consequences

A project can serve its CLI on UDS and a frontend on TCP from one daemon,
with one router, one lock and one shutdown. `--endpoint X` gives `[X]` and
behaves exactly as before. Two public signatures break: `DaemonConfig`
(`endpoint_flags`) and `run_with_cleanup_and_bound` (`&[Endpoint]`); every
caller, including the template `main.rs` and the test support, changes in the
same stack. A single failing listener now stops the whole daemon. A TCP
listener has no authentication, so the documentation says to bind it to
loopback. The single-endpoint resolver returns only the first endpoint, so a
CLI that uses it reaches the daemon on the first configured endpoint.

### Alternatives Considered

- Keep one listener per daemon and run a second daemon for TCP. Rejected
  because a second daemon on the same instance root fails on `daemon.lock`,
  and a second instance root means a second database.
- Bind each endpoint independently and keep serving on the ones that bound.
  Rejected because a partly bound daemon is not the daemon the configuration
  asked for, and a client of the failed endpoint cannot reach it.
- Keep serving on the other listeners when one listener fails while serving.
  Rejected because the daemon would keep running in a state the
  configuration did not ask for; fail-fast returns the error to the caller.

### Implementation

Enforced by: the tests named in the transport-dual design:
`resolve_endpoints_precedence_and_single_compat`,
`resolve_endpoints_rejects_duplicates`, `serves_same_router_on_uds_and_tcp`,
`on_bound_called_once_with_all_endpoints`,
`second_bind_failure_releases_first`, `drain_spans_both_listeners`,
`lock_contention_with_disjoint_endpoints` and `readiness_lines_per_endpoint`.

### Related Documents

- [ADR-RUN-0201](architecture.md): amended by this ADR
- [ADR-TRN-0002](sc-transport/architecture.md): decisions 2, 7 and 10 amended by this ADR
- [ADR-RT-0001](sc-runtime/architecture.md): amended by this ADR
- [ADR-RT-0004](sc-runtime/architecture.md): amended by this ADR
- [ADR-RT-0005](sc-runtime/architecture.md): amended by this ADR
- [REQ-RUN-0205](requirements.md): one router served on every listener
- [REQ-TRN-0001](sc-transport/requirements.md): endpoint resolution
- [REQ-RT-0001](sc-runtime/requirements.md): the start-up order and bind
- [REQ-RT-0005](sc-runtime/requirements.md): graceful shutdown

---

## ADR-RUN-0301: One store crate per database backend

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: one code path to SQL and the SQLite-plus-Postgres pairing stated by the owner; one crate per backend is a design recommendation forced by sqlx 0.9  

### Context

SC projects commonly pair SQLite (fast local traffic) with Postgres (a shared
aggregate across hosts), with different schemas and roles. sqlx's `query!`
macros check each query at compile time against a live or cached schema for
one database, and sqlx 0.9 requires a separate crate per database to keep
checked queries. Its `sqlx.toml` lets each crate name its own database URL
variable, so two such crates can build in one workspace.

### Decision

1. A store is one crate in the generated project for one engine. Amended
   2026-12-02 by [ADR-RUN-0023](architecture.md) decisions 10 and 12: the
   crate holds no connection, pool or row read and write code and is bound to
   no sqlx driver. The rows 'sqlx feature', 'Offline query data' and 'Default
   pool' are superseded and removed; the row 'Migrations' is replaced by
   [ADR-RUN-0024](architecture.md) and removed.
   **OPEN:** whether the row 'URL variable' keeps a use without `query!` is
   not decided.

   | | `store-sqlite` | `store-postgres` | `store-mysql` |
   |---|---|---|---|
   | URL variable in `sqlx.toml` | `SQLITE_DATABASE_URL` | `POSTGRES_DATABASE_URL` | `MYSQL_DATABASE_URL` |
   | Rendered package | `<project>-store-sqlite` | `<project>-store-postgres` | `<project>-store-mysql` |

2. Superseded 2026-12-02 by [ADR-RUN-0023](architecture.md) decision 12
   (`EngineStore`, `OpenConfig`, `StoreError`, `RowRecord`). Rows are read
   and written through `Storage<T>`, and a storage failure is a
   `StorageError` (REQ-STO-0001, REQ-STO-0004).
3. sqlx is a dependency of `sc-runtime-db-sqlx`, and a two-store adaptor
   depends on the two adapter crates (amended 2026-12-02 by
   [ADR-RUN-0023](architecture.md) decision 12). `service` depends on the
   adaptor. A one-store layout has no adaptor, and `service` depends on that
   store. `daemon` and `cli` do not depend on `store-*`. Amended 2026-10-25.
4. A SQL query is written for one backend. No layer runs one SQL string on
   more than one engine; each engine's SQL text is built by that engine's own
   code in `sc-runtime-db-sqlx` or `sc-runtime-db-sqlite` (amended 2026-12-02,
   [ADR-RUN-0023](architecture.md) decision 12). Stores in one application use the same schema or a
   similar schema, and one shared trait or a different trait per store
   ([REQ-RUN-0327](requirements.md), [REQ-RUN-0328](requirements.md)).
5. Store crates are template code owned by the project. `sc-runtime` MUST only
   call the project's stores closure and MUST NOT inspect its result.
6. The template adaptor (`template/crates/store-adaptor`), as consumer source,
   is the one place rows move between stores, including a local cache
   ([ADR-RUN-0305](architecture.md)). The sc-runtime crates and the framework
   crates do not move rows between stores. This repository does not contain a
   replication mechanism, an outbox, or a routing policy.
   Amended 2026-10-25 by [ADR-RUN-0305](architecture.md).
7. The layouts a new application can use are [REQ-RUN-0326](requirements.md).
   v0.1 generated the SQLite store only. Sprint `b-8` accepts the six layouts
   in that requirement. SQL Server is out of scope because sqlx has no driver
   for it. Amended 2026-10-25.

Closed 2026-12-02: the reader pool size is an open option of the SQLite adapter (REQ-DBSQ-0015).

### Consequences

Both backends can build in one workspace. Each service function uses
whichever store it needs. The SQLite default (many readers, one write
connection) is correct under concurrency with no custom code. The batched
write actor from the atm-core project is the known upgrade when a project
measures write contention; it is not part of v0.1. Amended 2026-12-02: the
SQLite path is the writer of `sc-runtime-db-sqlite`
([ADR-RUN-0023](architecture.md) decision 2).

### Alternatives Considered

- A portable query layer that runs one query on several backends. Rejected
  because sqlx's checked queries are per database, and the two stores have
  different schemas and roles anyway.
- One store crate with a cargo feature per backend. Rejected because sqlx 0.9
  requires a separate crate per database for checked queries. Amended
  2026-12-02: this reason does not apply to the run-time SQL of the port
  ([ADR-RUN-0023](architecture.md) decision 12).
- The atm-core batched write actor as the SQLite default. Rejected for v0.1
  because it is custom code; the standard read-pool plus write-connection
  arrangement needs none. Superseded 2026-12-02 by
  [ADR-RUN-0023](architecture.md) decision 12.

### Implementation

**Enforced by:** the generated workspace's dependency edges, inspected with
`cargo metadata` per fixture ([REQ-RUN-0301](requirements.md)): no generated crate depends
on sqlx directly, and a two-store layout's adaptor depends on the two adapter
crates (amended 2026-12-02); `service` depends on the adaptor; a one-store layout has no
adaptor and `service` depends on that store; `arch-qa` review for points 4 to 6.
Amended 2026-10-25.

### Related Documents

- [REQ-RUN-0308](requirements.md): the generated `store-sqlite` crate.
- [REQ-RUN-0201](requirements.md): all three surfaces reach SQL through one service
  function.
- [REQ-RT-0003](sc-runtime/requirements.md): `sc-runtime` never inspects `Stores`.
- [ADR-RUN-0303](architecture.md): the full crate graph of a generated project.
- [ADR-RUN-0305](architecture.md): the consumer adaptor that moves rows between the two stores.

---

## ADR-RUN-0307: write_rows upserts one row identity

**Status:** Active  
**Decision Date:** 2026-10-27  
**Source:** arch-qa ARCH-002, 2026-10-27. The upsert contract is recorded here so the earlier sentence stays intact.  
**Amends:** [ADR-RUN-0301](architecture.md) point 2  

### Context

[ADR-RUN-0301](architecture.md) point 2 says `write_rows` replaces the named
table: it clears the rows, then inserts the batch, so a second copy does not
return `Conflict`. The generated stores upsert one row identity and do not
clear the table. Writing that contract into the Active sentence of point 2
is not how an ADR changes. A later ADR names the decision it amends.

### Decision

1. `write_rows` upserts one row identity and does not clear the table.
   Distinct identities accumulate, so `abc` and `ABC` both remain. A second
   write of the same identity replaces that row and does not return
   `Conflict`.
2. This decision amends the `write_rows` sentence of
   [ADR-RUN-0301](architecture.md) point 2. Amended 2026-12-02:
   [ADR-RUN-0023](architecture.md) decision 12 supersedes that point and the
   mention of `EngineStore` and `StoreTarget` here, and keeps the rule that a
   write replaces the row with the same identity (REQ-STO-0001).

### Consequences

Distinct identities stay in the destination table. A second write of the same
identity replaces that row and does not return `Conflict`. The template
stores follow this contract. They do not clear the table before the write.

### Related Documents

- [ADR-RUN-0301](architecture.md) point 2, the `write_rows` sentence this decision amends.

---

## ADR-RUN-0305: SQLite and Postgres meet in a generated consumer adaptor

**Status:** Active  
**Decision Date:** 2026-10-25  
**Source:** Owner, 2026-10-25. The storage plan is a generated adaptor in the consumer repository.  
**Amends:** [ADR-RUN-0301](architecture.md) points 4 and 6  

### Context

SC projects pair a local SQLite database with a remote Postgres or SQL database. The local database is a cache. A cache moves rows between the two stores. The first phase-b writeup put that pairing behind one `StorageBackend` and one constructor that accepted both `sqlite://` and `postgres://`. A query written for both engines is forbidden by [ADR-RUN-0301](architecture.md) point 4. That writeup was deleted. The pairing itself is the plan.

### Decision

1. SQLite and the layout's one sqlx engine meet in an adaptor crate generated into the consumer repository. That engine is Postgres or MySQL. Amended 2026-10-25.
2. The copy adaptor is a local SQLite database with the remote schema, for faster or offline access.
3. The host-aggregate adaptor is one SQLite database for this host and a Postgres database that aggregates many hosts. The same shape uses MySQL when MySQL is the layout's one sqlx engine. The consumer repository defines the rollup. Amended 2026-10-25.
4. `just new` (`scripts/new_project.py`) generates the adaptor and its models. The library crate `sc-runtime` does not.
5. Generation flags name tables and columns that exist on only one of the two stores. Skipping a table is allowed in either direction.
6. Every consumer repository gets the same generated implementation of a common pattern. Amended 2026-12-02 ([ADR-RUN-0023](architecture.md) decisions 10 and 12): the adaptor moves rows by reading and writing row types through `Storage<T>` of the two adapters, and each engine's SQL is built in that engine's adapter.
7. An adaptor that is neither the copy pattern nor the host-aggregate pattern is written by the consumer. Amended 2026-12-02: the words 'from the store building blocks' are superseded ([ADR-RUN-0023](architecture.md) decision 12).
8. The consuming application schedules synchronization. The adaptor starts no timer.
9. The consumer adaptor moves rows between the stores. The sc-runtime crates do not.
10. Two stores in one application use the same schema or a similar schema.
11. Two stores in one application use one shared trait or a different trait per store.
12. A generated package name is the project name, a hyphen, and its role.
13. Row type structs are in `<project>-schema`. `<project>-types` is for non-database types. The adaptor depends on `<project>-schema`.
14. Superseded 2026-12-02 by [ADR-RUN-0023](architecture.md) decision 12 (`RowRecord`).

### Consequences

[REQ-RUN-0313](requirements.md) through [REQ-RUN-0330](requirements.md) are this decision. Phase b plans them with the writer, the lint profile, and sc-cron: eight sprints, `b-1` through `b-8`. The adaptor is rendered for a layout that has SQLite and a SQL engine. The rusqlite writer sprint does not replace the template sqlx store.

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
**Decision Date:** 2026-09-19  
**Amended:** 2026-10-25 by [ADR-RUN-0305](architecture.md), [REQ-RUN-0329](requirements.md), and [REQ-RUN-0330](requirements.md)  
**Source:** sc-runtime design, 2026-09-19: the generated-project crate table is a design recommendation accepted for sprint planning. The edges to `sc-command`, the edge `daemon` -> `api-types` and the location of `Stores` are not in that table; they follow necessarily from the design's own code for a service function, a REST handler and an MCP tool, as stated in each point  

The role names in this ADR stay the roles. The published package name is the project name, a hyphen, and the role. `<project>-schema` holds the table description and the row structs. `<project>-types` holds non-database types. The adaptor depends on `<project>-schema` and on the store crates whose rows it moves. `service` depends on the adaptor. `daemon` and `cli` do not.

### Context

A project rendered from `template/` is a Cargo workspace of small crates:
`api-types`, one `store-*` crate per database backend, `service`, `daemon` and
`cli`. The boundaries exist for mechanical reasons. sqlx needs one crate per
database for its compile-time query checks. Amended 2026-12-02: this reason ended when `query!` was given up ([ADR-RUN-0023](architecture.md) decision 10); what the `store-*` crates hold is the OPEN line of [REQ-RUN-0301](requirements.md). The CLI must not link the daemon's
dependencies (axum, rmcp, sqlx), which forces `cli` and `daemon` apart and
puts the structs they share into `api-types`. `service` is separate so that
REST and MCP have exactly one place to call.

The design's crate table omits edges that its own code needs. A service
function returns `Result<Widget, OpError>`, and `OpError` is defined in
`sc-command`. A `daemon` handler returns `Envelope<T>`, calls `into_mcp()`
(both from `sc-command`, the second only with its `server` cargo feature) and
names `api-types` structs.

### Decision

The owner of these edges and of their criteria is
[REQ-RUN-0301](requirements.md); this ADR records the decision behind them.

1. Required edges:

   | Crate | MUST depend on | Source of the edge |
   |---|---|---|
   | `api-types` | `serde`, `schemars`, `utoipa` | design table |
   | `store-*` | superseded 2026-12-02: the crate holds no connection, pool or row read and write code. **OPEN:** its required edges are not decided | [ADR-RUN-0023](architecture.md) decision 10 |
   | `service` | the adaptor, `api-types`; `sc-command` with default features | design table; `sc-command` follows from service functions returning `OpError` |
   | adaptor | `<project>-schema` and the two adapter crates (amended 2026-12-02, [ADR-RUN-0023](architecture.md) decision 12) | [ADR-RUN-0305](architecture.md), [REQ-RUN-0324](requirements.md) |
   | `daemon` | `service`, `sc-runtime`, `sc-config`, `sc-transport`, `sc-observability`, and `sc-observability-types`; `api-types`; direct `sc-command` with its `server` cargo feature; optional `sc-cron` behind generated feature `cron`; the adapter crate of each engine of the layout, `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx` (amended 2026-12-02, [ADR-RUN-0023](architecture.md) decision 11) | design table and composition-root contract; handler/configuration types require the direct command/transport/types edges; the embedding application owns optional cron |
   | `cli` | `api-types`, `sc-transport`, `sc-command`, `sc-config`, none with the `server` cargo feature | design table |

2. No generated crate depends on sqlx directly; sqlx is a dependency of `sc-runtime-db-sqlx` (amended 2026-12-02, [ADR-RUN-0023](architecture.md) decision 12). Only `service` and the adaptor depend on `store-*` crates. `service` depends on the adaptor. `daemon` and `cli` do not. Amended 2026-10-25.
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

`service` takes `sc-command` as a direct dependency: by point 7 it may not
depend on `sc-runtime`, so a re-export cannot reach it. The generated daemon
also takes `sc-command` directly with `server`; `sc-runtime` does not re-export
it. The daemon crate defines `AppConfig` and owns full-observability/optional
cron composition. The CLI loads its own client configuration and does not
depend on the daemon crate for that type.

### Consequences

`cargo build -p cli` links none of axum, rmcp or sqlx
([NFR-RUN-0001](requirements.md)). There is one code path to SQL, through `service`.
Because `Stores` lives in `service`, `daemon` names `service::Stores` in its
stores closure, its routes and its MCP tools without depending on a store
crate or on sqlx.

### Alternatives Considered

- One generated crate holding daemon, CLI and queries. Rejected because the
  CLI would link axum, rmcp and sqlx, and sqlx needs one crate per database. Amended 2026-12-02: this reason ended when `query!` was given up ([ADR-RUN-0023](architecture.md) decision 10); what the `store-*` crates hold is the OPEN line of [REQ-RUN-0301](requirements.md).
- Defining `Stores` in `daemon`. Rejected because `service` functions take
  `&Stores` and `service` cannot depend on `daemon`, which depends on it.
- Defining `Stores` in `api-types`. Rejected because `api-types` would then
  depend on the store crates and, through them, put sqlx into the CLI.

### Implementation

**Enforced by:** the criteria of [REQ-RUN-0301](requirements.md), run per fixture by the
fixture matrix ([REQ-RUN-0701](requirements.md)): `cargo metadata --format-version 1` in
the rendered project shows the required edges of point 1, and sqlx appears
under `[dependencies]` in no generated manifest (amended 2026-12-02); for point 5,
`cargo tree -p cli -e normal --prefix none` prints no line beginning with
`sqlx `, `axum `, `rmcp `, `sc-runtime `, `service `, `daemon ` or a `store-`
crate name followed by a space; `arch-qa` review of `template/` for point 3.

### Related Documents

- [REQ-RUN-0301](requirements.md): owner of the generated workspace layout, its edges and
  the two OPEN questions.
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

---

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
**Decision Date:** 2026-09-19  
**Amended:** 2026-10-26 by sprint b-8. The post hook, `hooks/prefix_packages.py`, and `--allow-commands` are part of the generate command.  
**Source:** sc-runtime design, 2026-09-19: the design describes these `cargo-generate` behaviours and marks them as unverified, to be confirmed by the spike before anything relies on them. Split out of ADR-RUN-0401 so that it holds only accepted decisions  
**Acceptance:** made Active, or amended, by sprint a-1. Amended again 2026-10-26.

### Context

[ADR-RUN-0401](architecture.md) fixes the pipeline: `cargo-generate` renders
the Rust workspace from `template/` with no prompt, from a values file; options
include or exclude whole files; `AGENTS.md.j2` and `CLAUDE.md.j2` reach the
generated project unrendered so that `sc-compose` can render them. Each of
these relies on a `cargo-generate` behaviour that sprint a-1 verified on
cargo-generate 0.25.1. That is the pinned version.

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
   Package naming stays [ADR-RUN-0305](architecture.md) point 12. This point
   records the hook. The driver does not rewrite lines inside a `Cargo.toml`.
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

### Consequences

Sprint a-1 proved V3a, V3b, V4a, and V4b on cargo-generate 0.25.1
(`cargo generate --version` prints `cargo generate-generate 0.25.1`). That is
the pin for the driver tool check and for CI.

Plain `cargo generate` on `template/` still builds a workspace without Wyvern
and without the driver. It must pass `--allow-commands`, and `python3` must
be on `PATH`, because the post hook prefixes package names. A two-store value
of `db` also makes that hook install one `crates/store-adaptor` directory.
Amended 2026-10-26.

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

**Enforced by:** before acceptance, the scratch template and values file of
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

## ADR-RUN-0011: No sleep or `block_on` on the hot path; no `Mutex` guard across `.await`

**Status:** Active  
**Decision Date:** 2026-10-25  
**Source:** Owner, 2026-10-25. These crates run on macOS, Linux, and Windows, and some sit on a high-rate write path. The rusqlite writer drains with `yield_now` inside a 1 ms budget. [sc-lint#640](https://github.com/randlee/sc-lint/issues/640) asks `sc-lint-runtime` for the rules. sc-lint 0.8.0 does not have them.

### Context

[ADR-RUN-0007](architecture.md) already forbids blocking a Tokio worker on a request path. The calls that stall a worker, or that stretch the writer's 1 ms coalesce window out to the OS timer, are not rules in `sc-lint-runtime` 0.8.0. That analyzer ships `SCB-RUNTIME-001` and `SCB-RUNTIME-002` only.

`std::thread::sleep`, `sleep_until`, `tokio::time::sleep`, and `block_on` are call names a grep can see. A `std::sync::Mutex` guard held across `.await` is a lifetime. A grep cannot see it. `clippy::await_holding_lock` can, and it is not part of `cargo clippy -D warnings`.

### Decision

1. Production code under `crates/` and `template/` MUST NOT call `std::thread::sleep`, `std::thread::sleep_until`, `tokio::time::sleep`, `tokio::time::sleep_until`, `Runtime::block_on`, `Handle::block_on`, or `futures::executor::block_on`.
2. Production code MUST NOT hold a `std::sync::Mutex` guard across `.await`.
3. `yield_now` is legal. It is how the rusqlite writer fills its batch budget.
4. Until [sc-lint#640](https://github.com/randlee/sc-lint/issues/640) is in the pinned `sc-lint` and this repo's `minimum_version` requires that release, `just lint` greps `crates/` and `template/` for the calls in point 1. A match fails unless a `cfg` predicate that requires `test` guards it, the file is reached only by a `mod name;` under such a cfg, or the match line has a same-line allow comment. `#[cfg(test)]` and `#[cfg(all(test, feature = "test-util"))]` require `test`. A `mod name;` under either cfg exempts the included module file and the modules that file includes. A cfg that can hold with `test` unset does not exempt the match. The grep is removed when those rules replace it.
5. The grep does not satisfy point 2. Review of a `std::sync::Mutex` guard held across `.await` is mandatory on every change that adds a lock or an `.await`. `arch-qa` performs that review.
6. A local allow is legal only where a corner case must break the practice, and the reason is written on the allow. That case is usually test code. The production path, including the hot path, follows points 1 and 2. A profile-wide or file-wide exclusion is not that allow.

### Consequences

Sprint `b-2` keeps the grep until sc-lint#640 lands, then deletes it and raises `minimum_version`. Point 2 is in force now, reviewed by `arch-qa`, and becomes a `sc-lint-runtime` failure when that issue ships.

### Alternatives Considered

- Waiting for sc-lint#640 with no interim check. Rejected. The call ban is enforceable today.
- Treating a grep for `Mutex` or `.lock()` as the point 2 check. Rejected. It flags locks that are dropped before `.await` and misses a guard that is still in scope.

### Related Documents

- [ADR-RUN-0007](architecture.md): async end to end on Tokio.
- [NFR-RUN-0002](requirements.md): the request-path ban on `block_on` and `std::thread::sleep`.
- [sc-lint#640](https://github.com/randlee/sc-lint/issues/640): the `sc-lint-runtime` rules that retire the grep.

## ADR-RUN-0012: Rusqlite writer is its own crate; template stores stay sqlx

**Status:** Superseded  
**Superseded by:** ADR-RUN-0023  
**Decision Date:** 2026-10-25  
**Source:** Owner, 2026-10-25. Copy the atm-core writer machine into a library crate. Do not put it behind a SQL trait shared with sqlx. Amends the "rejected for v0.1" alternative in [ADR-RUN-0301](architecture.md) for this crate only, and the absent-write-actor sentence in [ADR-RUN-0008](architecture.md). Points 1–7 of ADR-RUN-0301 stay in force for generated stores.

### Context

*Note, 2026-12-02: ADR-RUN-0023 supersedes this record in full (its decision 12). The text below is kept as history and binds nothing.*

[ADR-RUN-0301](architecture.md) binds `template/crates/store-sqlite` to sqlx 0.9, typed `query!` functions, a read pool plus one write connection, and no write actor. A `StorageBackend` whose `execute` and `query` run the same SQL on rusqlite and on Postgres is the portable query layer that ADR rejects.

The measured atm-core path is a different mechanism: one rusqlite connection on one thread, a bounded channel, a 1 ms `yield_now` drain, `BEGIN IMMEDIATE`, one savepoint for a contiguous run of batchable executes, and a reply only after commit. Callers that need a second database construct a second writer. `sc-runtime` does not open either one.

### Decision

1. `sc-runtime-db-sqlite` is a workspace crate. Its public handle is `SqliteWriter`. It depends on no other workspace crate. `sc-runtime`, `sc-config`, `sc-transport`, and `sc-command` do not depend on it. Template `store-sqlite` does not depend on it.
2. There is no `StorageBackend`, no `sc-runtime-db`, no `sc-runtime-db-sqlx`, and no `sc-runtime-db-fsqlite` in this phase. Documents under `docs/sc-runtime-db/`, `docs/sc-runtime-db-sqlx/`, and `docs/sc-runtime-db-fsqlite/` are withdrawn. `docs/sc-runtime-db-sqlite/` is rewritten by sprint `b-1` to this contract.
3. `SqliteWriter::execute` enqueues. The writer thread is the only rusqlite caller. Contiguous executes share one savepoint inside one `BEGIN IMMEDIATE` transaction. Each caller is answered only after that transaction commits. A `transaction` closure runs alone on that thread and is not folded into another caller's batch.
4. `yield_now` is the drain. `sleep`, `sleep_until`, and `block_on` are not. A `std::sync::Mutex` guard is not held across `.await` ([ADR-RUN-0011](architecture.md)).
5. `SqliteWriterError` is the crate's one error enum. It is not `Box<dyn Error>` and not an observability `ErrorCode`.
6. The facade does not gain a `.db()` method and does not inspect the writer. A project that wants the actor depends on this crate itself. A second database is a second `SqliteWriter` the project constructs.
7. `SqliteWriter::open` takes a path and nothing else. The channel capacity, batch budget, write deadline, and shutdown join are the constants in the crate architecture. A production caller does not pass options.

### Consequences

Sprint `b-1` lands the crate, its boundary manifest, and the rewritten crate doc. The template sqlx store is unchanged. This sprint does not add a Postgres store. `store-postgres` is sprint `b-5`. `store-mysql` is sprint `b-6`. Amended 2026-10-25.

### Related Documents

- [ADR-RUN-0301](architecture.md) points 1–7.
- [ADR-RUN-0011](architecture.md).
- [REQ-RUN-0001](requirements.md), [REQ-RUN-0005](requirements.md), [REQ-RUN-0308](requirements.md).

## ADR-RUN-0013: sc-cron is the cron crate

**Status:** Active  
**Decision Date:** 2026-10-25  
**Amended:** 2026-10-29. Point 3 records the pre-release schema baseline; point 4 and the consequences define the b-16 extensible host interface and b-17 hook environment; approved ANC-027 through ANC-042 govern this amendment.
**Source:** Owner, 2026-10-25. Port beads-cache `crates/sc-cron` as an optional drop-in. Configuration is one SQLite table. Schedules are cron strings. The hook is Rust or a Python module, as atm-core does with `atm-cron`. A richer scheduling API is the consumer's.

### Context

*Note, 2026-12-02: ADR-RUN-0023 and ADR-RUN-0024 supersede the sentences of this record that ADR-RUN-0023 decision 12 names; decisions 1 and 3, the title and the Related line on ADR-RUN-0012 were amended on that date.*

beads-cache `develop` already contains `sc-cron`, extracted from atm-core's `atm-cron` (beads-cache ADR-BDC-0006). It is a tokio scheduler with a rusqlite schedule store, generation fencing, and a generic JSON payload. It depends on no beads-cache or ATM type. That ADR says the crate moves to sc-runtime unchanged once this team accepts it.

The expression parser on that branch refuses a five-field string. A normal crontab string is five fields, minute first. atm-core runs a cron hook as `python3 <module> <hook-name>` with one JSON object on stdin (`cron.tick`, `cron.stop`). A consumer may instead point the same schedule at a Rust function. beads-cache's sync job calls the beads CLI and API. beads owns the Dolt database. That consumer does not open Postgres.

### Decision

1. `sc-cron` is an optional workspace crate, ported from beads-cache `crates/sc-cron`. Its workspace edges are those of ADR-RUN-0023 decision 11 (amended 2026-12-02). No other workspace crate depends on it. The generated daemon names it as an optional dependency only: feature `cron` enables it and feature `monty` implies `cron` plus `sc-cron/monty`; neither is a default feature. Comments and schema descriptions may name the crate without adding another manifest edge. `sc-runtime` does not start it.
2. A normal schedule string is five fields in UTC: minute, hour, day of month, month, day of week. `@yearly`, `@monthly`, `@weekly`, `@daily`, and `@hourly` stay valid. A six-field string, seconds first, stays valid so a spec already written that way still parses. A five-field string is minute-first and is not read as seconds.
3. Configuration is one table in an application database, reached through the storage that the composition root passes (ADR-RUN-0023 decision 5; amended 2026-12-02). A row holds the name, the cron string, the timeout, a JSON payload, the hook target, and the canonical Python/Monty hook-environment document from [ADR-RUN-0016](architecture.md). The crate ships the schema spec of that table (ADR-RUN-0024; amended 2026-12-02). It does not own the rest of the database. Schedule writes go through `Storage<CronRow>` (ADR-RUN-0023 decision 5; amended 2026-12-02). Sprint b-17 defines the first published schema at `SCHEMA_VERSION = 1`; it has no compatibility obligation or migration ladder for unreleased development cuts. Amended 2026-10-28.
4. The hook target is a Rust function, a Python module, or application-supplied in-process Monty source under feature `monty`. Monty source is embedding-chosen text, not a cache file, and does not use `monty-pool`, `monty-fs`, or `monty-runtime`. The hook names are `cron.tick` and `cron.stop`. Python and Monty receive the `sc-cron.hook.v1` JSON object with required `protocol`, `event`, `schedule`, `payload`, and `deadline` members; it has no beads, bd-cache, or ATM field. One Monty REPL is retained per schedule name and is not dropped or replaced until the feed inside it returns. The worker gates stop then tick: a `disable` or `delete` answer skips `cron_tick`, and a `continue` answer plus a queued replace, external delete, external disable, or shutdown skips `cron_tick` and writes no outcome. `monty_feeds_outstanding` counts feeds whose outcome write has not finished. Shutdown drains every in-flight join at once and does not abort a Monty join. When that count is above zero at the handle deadline, in-flight Rust or Python joins are aborted and recorded `TimedOut`; the worker task is aborted only when the count is zero. `run_due` publishes a per-name in-flight mark before it spawns a Monty feed. Monty timeout for VM execution is `max_feed_duration`, observed only at interpreter checkpoints, with `max_memory` unset.

   Monty hosts are application-owned registrations in an immutable `MontyHostRegistry` installed with `Scheduler::with_monty_hosts`. The empty registry registers no application call. `MontyHostHandler: Send + Sync` accepts a `MontyHostCall` containing its name, positional/keyword JSON arguments, schedule name, hook phase, and row deadline and returns `Result<serde_json::Value, CronError>`; matching closures are supported. Registration rejects invalid identifiers, duplicate names, and reserved `__hook`, `cron_stop`, and `cron_tick` bindings with `InvalidSpec`. Source can invoke registered functions but cannot install or replace handlers. An unregistered name fails with `HOST_UNDEFINED`. Bridge argument conversion and supplied CLI adapter shape rejection fail with `HOST_DENIED`; a custom handler's returned error, including `CronError::InvalidSpec`, records `HOST_CALL_FAILED` after configured-value redaction. Private typed dispatch preserves supplied-adapter errors without parsing custom error prose. The host checks the row deadline before and after a synchronous handler, but cannot preempt arbitrary application code.

   Phase B supplies opt-in `sc_compose_run(subcommand, args)` and `atm_run(subcommand, args)` adapters through this same registry. `ScComposeHostConfig` and `AtmHostConfig` select non-empty executable paths (defaults `sc-compose` and `atm`) and working directories (default the daemon directory captured at configuration). Each adapter accepts one command/subcommand string and an optional list of string arguments, with no keyword arguments. It forwards the non-empty command/subcommand followed by those ordered arguments directly as argv, never through a shell. Every command/subcommand is supported; flags including `--root` are forwarded unchanged. Neither adapter forces render arguments or temp-root staging. Scripts choose arguments, not the configured executable or working directory. Both adapters share the existing blocking child driver in `monty_compose`, generalized for argv/cwd, with row deadline, process-group termination, and `MAX_HOOK_OUTPUT_BYTES` per stream. They do not call the async `process::supervise` from the blocking feed thread or introduce a runtime/`block_on` bridge. A completed child returns `{stdout, stderr, exit_code}`, including nonzero exits; script code decides how that result affects its hook. A deadline expiration records `TimedOut`; spawn, decoding, and capture-limit failures record stable host errors. The adapters receive the resolved environment snapshot from ADR-RUN-0016. Neither CLI is required when its adapter is unused. `render_template` is not a product requirement; an internal helper may remain an implementation convenience without becoming a mandatory registered host function.

   MVP accepts application-supplied Monty source without signatures, a separate script-approval mechanism, or a consumer option enabling such a mechanism. Capability registration and environment policy are enforced independently. In-process Monty and custom Rust handlers retain stack-overflow, allocator-abort, panic, and non-cooperative deadline risks; they are not an isolation boundary for hostile code.

   `ResourceTracker` pauses VM feed-time accounting during host suspension; the row deadline applies to CLI supervision and is checked around custom synchronous handlers. Monty feeds retain their REPL until returning, and the tick does not start CPython. `Getenv` and `GetEnviron` use the ADR-RUN-0016 snapshot; every other OS call remains denied. Executable basenames resolve through daemon launch `PATH`/Windows `PATHEXT` before child environment clearing; relative executable paths with components resolve against the daemon current directory captured when adapter configuration is built. The child uses the independently configured working directory.
5. A cache-sync adaptor lives in the consumer repo. It exposes the sync methods. A schedule row points at one of those methods, in Rust or in Python. `sc-cron` only fires the row. The consumer may wrap start, stop, and list in a richer HTTP, MCP, or CLI API. This crate does not ship that API.
6. `CronError` is the crate's one error enum. Its variants are `BadExpression`, `InvalidSpec`, `AlreadyActive`, `NotFound`, `HookFailed`, `Store`, and `Fenced`, with codes `BAD_EXPRESSION`, `INVALID_SPEC`, `ALREADY_ACTIVE`, `NOT_FOUND`, `HOOK_FAILED`, `STORE_FAILED`, and `FENCED`. `BadExpression`'s recovery text names the five-field form.
7. beads-cache remains a SQLite-only consumer. Its scheduled hook syncs through beads to Dolt. Postgres and the copy or host-plus-aggregate adaptors are other consumers' hooks, not part of this crate. After this crate is published, beads-cache depends on it from crates.io instead of carrying its own copy. That dependency change is beads-cache's work.

### Consequences

Sprint b-3 ports the scheduler, b-9 adds Monty, and b-10 proves production host suspension/resume. Those development artifacts do not freeze the final product API. Sprint b-16 implements the application-owned registry and the sc_compose_run/atm_run CLI adapters, removes the mandatory render_template surface, and enforces the production tool-crate exclusion in REQ-RUN-0005. Sprint b-17 supplies one Python/Monty/CLI environment snapshot and the first released schema baseline. No released API or database requires a compatibility alias or a migration ladder for development cuts. Schedule limits remain embedder-supplied under ADR-RUN-0014; sc-cron starts no timer inside a consumer adaptor, owns no consumer API, and ships no HTTP/MCP/CLI surface. In-process handler resource limits are cooperative; spawned CLI children retain bounded process supervision.

### Related Documents

- beads-cache ADR-BDC-0006.
- [ADR-RUN-0023](architecture.md). Cron rows go through the storage of an application database.
- [ADR-RUN-0014](architecture.md). Optional embedder-supplied schedule row limit.
- [ADR-RUN-0016](architecture.md). Explicit Python and Monty hook environments.
- [REQ-RUN-0001](requirements.md), [REQ-RUN-0005](requirements.md).

All production release crates (`sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, and `sc-cron`) exclude sc-compose and ATM crate dependencies and Rust imports. Boundary lint enforces the restriction, with production dependency-tree checks for external/transitive packages outside the boundary tool's workspace view. Dev-only test and benchmark references are allowed. External executable invocation is permitted.

## ADR-RUN-0014: Optional embedder-supplied schedule row limit

**Status:** Active  
**Decision Date:** 2026-10-27  
**Source:** Owner, 2026-10-27. Recorded in [decision-sync-scheduling-at-api.md](plans/phase-b/decision-sync-scheduling-at-api.md#owner-ruling-embedder-supplied-row-limit-2026-10-27).

### Context

[ADR-RUN-0013](architecture.md) keeps sc-cron a general scheduler: no two-row mutex, no global in-flight lock, and no beads-specific slot shape. Reloading schedules loads every row into memory; an uncapped row count is unsafe when schedules come from operators or configuration. Released applications must allow raising the ceiling without recompiling. sc-cron must not depend on `sc-config` ([ADR-RUN-0007](architecture.md)).

### Decision

1. The scheduler accepts an optional row limit at construction (`max_schedule_rows: Option<NonZeroUsize>` or equivalent). **`None`** is the library default and means no row-count enforcement.
2. The limit counts **every row** in the schedule table, **enabled and disabled**. `replace` on an existing name does not change the count. Deletes free capacity immediately.
3. When the limit is set, adding a row whose name is new while the table is already at the limit returns the existing **`CronError::InvalidSpec`** (detail names the limit and current count). No new error variant ([ADR-RUN-0013](architecture.md) point 6 stays seven variants). Lowering the limit below the current row count never deletes rows; only new names are rejected until the count is under the limit. The check runs in the same store transaction as the insert.
4. **Generated sc-runtime applications** ship a sc-config key (name chosen by the template; default **`10`**) that the daemon reads at startup. Sentinel **`0`** or **`null`** in JSON means unlimited (`None` passed to sc-cron). The embedder maps config to the scheduler parameter; sc-cron never reads sc-config files.
5. **v1:** the limit is applied when the embedder builds or opens the scheduler (daemon startup). **v2 (optional):** a reconfiguration API (for example `set_max_schedule_rows`) may apply a config reload without process restart.

### Consequences

Sprint **`b-12`** implements the API, store count check, template default, and doc updates in `docs/sc-cron/` ([sprint-b-12-sc-cron-schedule-row-limit.md](plans/phase-b/sprint-b-12-sc-cron-schedule-row-limit.md)). beads-cache may enforce its own sync semantics; that is not sc-cron's default ceiling.

### Related Documents

- [ADR-RUN-0013](architecture.md), [ADR-RUN-0007](architecture.md).
- [decision-sync-scheduling-at-api.md](plans/phase-b/decision-sync-scheduling-at-api.md).

## ADR-RUN-0015: Benchmark campaigns in a controlled environment

**Status:** Active  
**Decision Date:** 2026-10-27  
**Source:** Owner, 2026-10-27. Sprint plan: [sprint-b-11-benchmark-monty-reports.md](plans/phase-b/sprint-b-11-benchmark-monty-reports.md).

### Context

Monty and sc-cron performance campaigns produce HTML and JSON under `site/reports/benchmark-<subsystem>/`. Timing data is meaningful only on a stable host. GitHub Actions runners are not a controlled benchmark environment and must not be treated as regression authority ([NFR-RUN-0005](requirements.md)).

### Decision

1. Benchmarks are **automated procedures**: agents follow `.claude/skills/benchmark-run/SKILL.md` (the `/benchmark-run` skill), which drives `scripts/benchmark/` recipes (`just --justfile scripts/benchmark/justfile …`) and subsystem `campaign.py` runners. This is repeatable automation, not ad-hoc manual timing.
2. **Authoritative timings** come only from a **controlled benchmark environment**. The primary reference host is **`atmbench@rand-m5`** (SSH). Campaign JSON records git SHA, `rustc` version, subsystem, cases, and a **host label** (`SC_BENCH_HOST_LABEL` or hostname). Baselines in `baselines.json` belong to that environment class.
3. **Default PR CI and root `just test`** do not run benchmark campaigns or `benchmark-gate`. CI may compile ignored bench tests; it does not produce benchmark regressions.
4. **Publish preflight** verifies committed controlled-host benchmark evidence using `scripts/benchmark/check_release_evidence.py` ([sprint b-11](plans/phase-b/sprint-b-11-benchmark-monty-reports.md)). A developer first runs the fresh workspace campaign on `atmbench@rand-m5`, commits JSON/HTML and the regenerated index under `site/reports/`, and quality manager reviews the results and measured build. Hosted preflight does not SSH to the controlled host. It fails closed on missing or invalid evidence, skipped cases, baseline failures, or release source differing from the measured source beyond added campaign reports/index updates. Identical source after a squash merge remains eligible. First-release measurement requires neither a published SDK nor an installed prerelease archive; registry-only consumer proof remains separate. Existing release-candidate tag policy is unchanged.
5. The platform layout is multi-subsystem: `scripts/benchmark/<subsystem>/` and `site/reports/benchmark-<subsystem>/`. The first subsystem is `monty`.

### Consequences

Sprint `b-11` implements the skill, layout, `benchmark-gate`, and the `benchmark-pass` entry in publish preflight. Operators coordinate access to the `atmbench` account; agents run the documented procedure.

### Related Documents

- [ADR-RUN-0011](architecture.md), [ADR-RUN-0013](architecture.md).
- [NFR-RUN-0005](requirements.md), [REQ-RUN-0005](requirements.md).

## ADR-RUN-0016: Explicit Python and Monty hook environments

**Status:** Active
**Decision Date:** 2026-10-28
**Source:** Owner, 2026-10-28. A daemon's ambient identity/team is not the
invoking agent's context. Daemon-scope API keys may be exposed by name, while
each schedule must be able to set or clear its own environment and resolve
authorized secret references or absolute `.env` files.

### Context

The Python hook currently inherits the complete daemon environment. Monty
denies all OS calls, including its existing `Getenv` and `GetEnviron` calls,
while the compose child inherits the complete daemon environment. That is an
inconsistent capability boundary and has caused difficult identity/team bugs
when a daemon starts under one agent and later executes another agent's
schedule. The invoking agent process may not even exist when a durable cron
entry runs.

Environment variables are not uniformly secrets. Durable values such as
`ATM_IDENTITY` and `ATM_TEAM` belong with a schedule. API keys may instead be
daemon-wide inherited values, explicit schedule values, references resolved
by an application secret provider, or values loaded from an authorized
absolute `.env` file. The library must support those choices without silently
capturing host values.

### Decision

1. `HookEnvironment` is one schedule-level contract for Python and Monty.
   Existing constructors default to empty. It contains ordered absolute
   `.env` sources and a name-keyed map whose operation is exactly one of
   `Set(String)`, `Reference(String)`, or `Clear`. A non-empty environment on
   a Rust target is invalid; trusted in-process Rust jobs keep the existing
   `Job` trait and may use the application/daemon environment directly.
2. `HookEnvironmentHost` is daemon scope. It names daemon-process variables
   that may be inherited, authorizes exact `.env` files or canonical roots,
   and holds an embedder-provided reference resolver. Every default is empty.
   The library never infers or captures an invoking caller's environment. The
   generated composition accepts a prebuilt host policy so an application can
   attach its resolver; config parsing never overwrites the trait object.
   Generated configuration exposes all three administrator lists:
   `allow_process`, `allow_dotenv_files`, and `allow_dotenv_roots`, each empty
   by default.
3. One immutable snapshot is resolved before `cron.stop` and shared with
   `cron.tick`: daemon allowlisted values first, `.env` files in declared
   order second, and schedule operations last. Set and a resolved reference
   replace prior values; clear removes a value. Missing daemon values and
   missing optional files are absent. Required-file, path-policy, parse, and
   reference failures fail closed before hook source runs. A reference request
   includes schedule identity, variable name, opaque reference, and the row
   deadline so the application can authorize per-schedule access. Resolution
   is deadline-bounded; expiration records `TimedOut`.
4. Python starts from an empty child environment and receives exactly that
   snapshot. Ambient inheritance remains possible only through an explicit
   direct-call `ChildEnv::Inherit`. Monty resumes only `Getenv` and
   `GetEnviron` against the same snapshot; missing or cleared names behave as
   absent and every other OS call remains denied. Source initialization is
   resumable only for environment reads so top-level `os.getenv` works while
   top-level registered host calls remain denied. Both sc_compose_run and
   atm_run children receive the snapshot and never inherit the daemon environment.
5. `.env` sources are full absolute paths, read at execution, capped, parsed
   as data rather than shell, and authorized after canonicalization so a
   symlink cannot escape an allowed file/root policy. Interpolation, command
   substitution, duplicate keys, and NUL are invalid. Authorization precedes
   missing-file classification; a missing optional file is accepted only when
   its expected canonical path is covered by an exact-file or canonical-root
   policy. Reference strings are opaque, persisted plaintext non-secret
   locators; the default resolver resolves none.
6. Explicit `Set` values are intentionally persisted as plaintext SQLite
   data. Values resolved from the daemon, a reference, or a file are never
   persisted. Every hook/provider-controlled detail or stop reason has each
   distinct non-empty resolved value replaced with `[REDACTED_ENV]` before its
   byte cap and before fixed codes/recovery, diagnostics, traces, outcomes,
   events, or persisted reasons are assembled. Stable codes, recovery text,
   metadata, and the canonical environment configuration write are never
   substituted; deliberate `Set` values remain plaintext schedule data. This
   covers Python output, Monty exception/return text, and both CLI adapters' stdout/stderr. Raw
   `HookOutput` remains available to a trusted direct PythonHook caller, but
   its `Debug` omits output content. Reference strings and provider error prose
   are never emitted.
7. sc-cron has not shipped a binary or package schema. Sprint b-17 therefore
   defines one first-release schema at `SCHEMA_VERSION = 1`. It validates
   the version and required usable columns/defaults/constraints/indexes;
   byte-for-byte SQL equality and exact column ordering are not gates.
   Incompatible development files are rejected without mutation with recreate
   guidance; there is no unreleased migration ladder to implement.
   Amended 2026-12-02 ([ADR-RUN-0024](architecture.md) decision 7): the
   version is the `schema_versions` row of the owner `sc-cron`. **OPEN:**
   whether the structural check stays is not decided (ADR-RUN-0024
   decision 10).
8. Environment names and values are UTF-8 and NUL-free. ASCII case-fold name
   collisions are rejected on every platform. An allowlisted non-Unicode
   daemon value fails closed rather than becoming absent. Runtime lookup and
   enumeration preserve spelling on Unix; Windows runtime keys are uppercased
   for both Python and Monty and lookup is case-insensitive, while persisted
   configuration retains original spelling. `MAX_ENV_NAME_BYTES` is 256,
   `MAX_ENV_DOTENV_SOURCES` is 16, every intermediate/final map is capped at
   `MAX_ENV_ENTRIES` (128), every stored/resolved value at 16 KiB, and the
   encoded block at 32,000 UTF-8 bytes. Python and both CLI adapter basenames are
   resolved to absolute programs from daemon launch policy before the child's
   `PATH` is cleared; relative program paths with components are absolutized
   against the captured daemon current directory. Secret-bearing `ChildEnv`,
   `ChildSpec`, and `PythonHook` debug output is value-free just like the
   environment model itself. The
   canonical JSON ordering and required first-release SQLite structure are
   tested as persistence behavior.

### Consequences

Sprint b-17 implements [REQ-CRON-0019](sc-cron/requirements.md) and
[NFR-CRON-0002](sc-cron/requirements.md), updates the generated daemon's
empty-default policy, and tests identical Python/Monty resolution. sc-cron
still reads no `sc-config` file and implements no secret backend. Applications
authorize agent-to-file access and provide reference resolvers. Monty
write-through `os.environ` mutation remains unsupported until Monty exposes
set/unset OS calls; sc-cron never mutates the daemon process environment.
Exact-value redaction mitigates accidental propagation, not transformation or
exfiltration by trusted hook code.

### Related Documents

- [ADR-RUN-0013](architecture.md).
- [sprint b-17](plans/phase-b/sprint-b-17-sc-cron-hook-environment.md).
- [REQ-CRON-0019](sc-cron/requirements.md), [NFR-CRON-0002](sc-cron/requirements.md).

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
`sc-observability-types` as its own `forbidden_edges` string. Criterion 5 of
REQ-RUN-0005 (any line beginning `sc-observability-types `) is what fails
those edges, because the analyzer will not.

a-2, a-3, a-4, and a-5 read this record before writing a manifest. Exit 0 on
a single crate needs a `[workspace]` with `[workspace.package].version`. A
tree with no `[workspace]` exits 3.

The production tool-crate exclusion is enforced across the five release crates
by the `production-tool-boundary` lint companion in `sc-lint.toml`: package
identity checks cover normal/build, renamed and target-specific dependencies,
production Rust imports, and Cargo normal/build transitive trees for supported
production features. Dev-only fixtures remain permitted. The Monty registry
and optional adapters are documented in [the generated example](sc-cron/monty-generated-example.md).


### Shared hook environment implementation (B17)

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
Amended 2026-12-02 ([ADR-RUN-0024](architecture.md) decision 7): the schema
version is the `schema_versions` row of the owner `sc-cron`. **OPEN:** whether
the structural check stays is not decided (ADR-RUN-0024 decision 10).
The library remains general purpose, with open application host registrations,
no signing/approval gates, and no production dependency on sc-compose or ATM.

## ADR-RUN-0018: Cooperative cron operation and owned shutdown contract

Phase C's default command intake completes this same pre-submission admission
contract with finite per-Scheduler capacity (default64, validated finite
pre-start override), immediate typed refusal rather than an unbounded wait
queue, and permits retained until physical completion after waiter cancellation.
Stop/cleanup remain independent; public commands cannot use private internal
paths to bypass capacity. NFR-RUN-0002 and the existing service-hardening
checklist section 7 motivate this operational bound. Existing row-limit and
scheduled-job concurrency decisions are unchanged; custom operation/executor
providers retain responsibility for their explicitly documented overload policy.

**Status:** Approved Phase C target; implementation planned. REQ-CRON-0020/0021
and [the Phase C contract](plans/phase-c/compatibility-contract.md) specify the
public receiver facade, legacy-safe store admission, directly mutable real
monotonic budgets, tracked public CRUD/query, restricted generation-fenced
cleanup, typed expiry and actual physical ownership. This extends ADR-RUN-0013
without changing the bundled schema, existing Rust/Python/Monty targets or environment
policy in ADR-RUN-0016. It preserves ADR-RUN-0017's temporary nominal command
logging port rather than claiming upstream observability cleanup.

Amended by: [ADR-RUN-0025](architecture.md) for the sentence on the shared real stop clock: the stop domain reads its grace and cleanup times from an injected clock, and production injects the real clock.

Caller absolute G/K permits equality. T=0 cancels immediately with no hidden
cleanup allowance or instantaneous-join promise. The shared real stop clock
is independent of schedule ManualClock; test-only forced expiry proves
propagation, while real-clock tests prove elapsed bounds. Unsupported stores
cannot enter cooperative mode, and provider overruns cannot become successful
bounded completion by dropping a waiter or emitting early status.

The framework charter retains custom ScheduleStore/schema and caller-owned
legacy integrations. The cooperative guarantees here apply to the standard
path and any custom provider explicitly implementing that capability. SQLite
hooks/TLS/interrupt are bundled-provider mechanisms, not requirements to use
SQLite in every application. Custom providers forward the live scope and
truthfully declare support or remain on the documented legacy path. C-5 proves
one application-field store example without changing shared Schedule/DTOs.

Human-approved commit clarification: G/K cut off new commit admission, not
universal physical commit/fsync completion. An owned commit_hook decision
briefly serializes stop/real-time/class/generation eligibility then releases
the controller lock before COMMIT. Admitted transactions may finish later and
remain physically owned. Report confirmed committed-late, explicit rollback
or indeterminate truthfully; expiry/Drop is not rollback evidence. No uncertain
mutation replay, expired-budget reconciliation or effects after physical
release. C-1 freezes typed TransactionOutcome/report/error policy, c-5 proves
the actual admission race and persisted state after join, c-4 proves packaged
behavior. This changes the prior strict physical-cutoff interpretation by the
explicit human decision, not a finding waiver or implementation PASS.


## ADR-RUN-0019: Optional standard cron command adapter and generated wiring

**Status:** Approved Phase C target; implementation planned. The new optional
`sc-cron-commands` library provides common start/end/list JSON and canonical
Envelope errors, with Rust/Python/Monty execution options. DTO-only defaults
use serde/serde_json and defaults-off command; optional scheduler adds cron.
Core command and runtime gain no cron/adapter reverse edge. This explicitly
amends ADR-RUN-0003's workspace graph and the product-API restriction of
ADR-RUN-0013 only for the separate adapter: scheduler core keeps no binary,
HTTP/MCP routes or configuration-file loading.

REQ-RUN-0332 adds default-off generation selection and real selected CLI/HTTP/
optional-MCP wiring, governed by ADR-CRNC-0001. C-1 owns new manifests/shared
declarations/contracts and injectable native-operation/executor/target-binding
ports; c-3 generic template projections, c-5 real core operations, c-6 concrete
adapter behavior, c-4 final selected-template binding and real prepublication/
registry integration. Canonical dev-only doubles and real context probe support
parallel work without production stubs. The actual
ATM start/end/list and ADR-069 inform the general verbs only: no ATM package,
team/phase/mandatory-until, six-field-only grammar or second response envelope.
Public CronOperations/CronExecutor ports also permit application behavior and
lifecycle policy replacement. The standard executor retains shared-context
safety; custom implementations document their own authorization, cancellation,
physical ownership and truthful error/outcome duties. C-6 extends existing
usage documentation with one selected-default recipe and the c-5 store-example
link; c-4 consumes it through real generated and registry-only composition.
No new plugin framework, automatic job start or private wiring is required.

## ADR-RUN-0022: New designs start from ports and adapters with four added rules

**Status:** Proposed  
**Decision Date:** 2026-11-29  
**Source:** Owner, 2026-11-29. The pattern and its rules are those of the
Hexide guideline (`randlee/hexide`, `README.md` at commit `d21b2a7`). That
guideline is a draft, so the rules that bind this repository are restated in
this record, and this record does not change when the guideline does.

### Context

The existing ADRs of this repository already decide parts of one pattern
without naming it: errors are returned as values
([ADR-RUN-0006](architecture.md)), the crate graph has a fixed direction
([ADR-RUN-0003](architecture.md)), and `sc-cron` takes its row limit as a
value and does not read configuration ([ADR-RUN-0014](architecture.md)).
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

### Consequences

A review checks a new edge, a new public item and a new copy of a capability
against decisions 2 to 5, and asks for the stated reason when one departs.
Code is not written for a rule alone: a port is added when two crates need
it, not before. The first application is the test harness for child
processes, which is cut to one implementation over
`sc_cron::process::supervise` with one stated Python departure.

### Enforced by

Decision 2: the boundary manifests and `sc-lint-boundary`
([REQ-RUN-0005](requirements.md)). Decision 4:
[ADR-RUN-0006](architecture.md) and each crate's error requirement.
Decisions 3, 5 and 7: architecture review of each plan and each change; no
tool checks them.

### Related Documents

- [ADR-RUN-0003](architecture.md), [ADR-RUN-0006](architecture.md),
  [ADR-RUN-0014](architecture.md).
- [REQ-RUN-0005](requirements.md).

## ADR-RUN-0023: One storage contract; SQLite writer and sqlx pool as adapters; cron as a consumer

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  
**Supersedes:** ADR-RUN-0012  
**Decision Date:** 2026-12-02  

### Related Documents

**Requirements:**

- REQ-STO-0001
- REQ-STO-0002
- REQ-STO-0003
- REQ-STO-0004
- REQ-STO-0005
- REQ-STO-0006
- REQ-DBSQ-0006
- REQ-DBSQ-0007
- REQ-DBSQ-0008
- REQ-DBSQ-0009
- REQ-DBSQ-0010
- REQ-DBSQ-0011
- REQ-DBSQ-0012
- REQ-DBSQ-0013
- REQ-DBSQ-0014
- REQ-DBSQ-0015
- NFR-DBSQ-0001
- NFR-DBSQ-0002
- REQ-DBSX-0001
- REQ-DBSX-0002
- NFR-DBSX-0001
- REQ-CRON-0022
- REQ-RUN-0333

**Architecture Decisions:**

- ADR-RUN-0007
- ADR-RUN-0011
- ADR-RUN-0014
- ADR-RUN-0015
- ADR-RUN-0022
- ADR-RUN-0305
- ADR-RUN-0307

### Context

The workspace has three storage paths. `sc-runtime-db-sqlite` is a blocking rusqlite writer that takes SQL text and that async callers reach through `spawn_blocking`. `sc-cron` opens its own rusqlite connection to its own database file, repeats the SQLite open policy and calls its store through `spawn_blocking`. The generated stores use sqlx, including the sqlx SQLite driver, and the Postgres and MySQL stores repeat each other. ADR-RUN-0012 withdrew the shared storage trait, and ADR-RUN-0013 gave cron a separate database.

**Problem Statement:**

A consumer cannot change engine without changing its code, cron rows cannot share the application's database or its writer, an application with SQLite links two SQLite client libraries, and the measured atm-core writer design is reachable only through a blocking call.

### Decision

1. `sc-storage` is a new workspace crate in the lowest layer. It holds the storage port: `Storage<T>`, `BlockingStorage<T>`, `StorageRow`, `AtomicStorage`, `TransactionSpec`, `StorageError` and `StorageErrorKind`. It names no database client and no other workspace crate.

2. `sc-runtime-db-sqlite` is the SQLite adapter. It ports the atm-core writer: one writer thread that owns the only write connection, a `tokio::sync::mpsc` channel of 256 with `oneshot` replies, async submission with an admission deadline and a reply deadline, typed row operations, a 1 ms `try_recv` drain, one `BEGIN IMMEDIATE` transaction per batch with savepoints and replay, replies after commit, and a pool of read-only reader threads. The writer and the readers are plain threads that hold no Tokio runtime.

3. `sc-runtime-db-sqlx` is a new workspace crate and the Postgres and MySQL adapter. Each engine is a cargo feature. It uses a sqlx connection pool and no writer channel. It does not enable the sqlx SQLite driver. Postgres and MySQL run writers concurrently, so its read-write transactions run at the serializable isolation level and are retried on a serialization failure.

4. Both adapters implement the same `Storage<T>` and `AtomicStorage`. Consumer row types stay with the consumer. No adapter defines a consumer's row type.

5. `sc-cron` is a consumer. It defines `CronRow` and `CronStorage` over the port, depends on `sc-storage` and on neither adapter, and receives its storage from the composition root. Its own rusqlite store and its own database file are removed. The row contents of ADR-RUN-0013 decision 3 carry over to `CronRow`, which adds the key `id` that `sc-cron` assigns (REQ-CRON-0022); its schema version follows ADR-RUN-0024.

6. Async and blocking follow reqwest's layout (owner, 2026-12-02). In `sc-storage` and in `sc-runtime-db-sqlite` the async items are defined in `src/async_impl/` and exported at the crate root under the default feature `async`; the blocking items are defined in `src/blocking/` and exported as the module `blocking` under the feature `blocking`. Neither folder names the other; code both use sits outside both. Each crate compiles with `async` alone, with `blocking` alone and with both together, and `cargo check` on those three feature sets is the check (REQ-STO-0005, REQ-DBSQ-0014). The blocking contract is `sc_storage::blocking::BlockingStorage<T>`, implemented by `sc-runtime-db-sqlite` on the same writer; the existing `SqliteWriter` type is kept as `sc_runtime_db_sqlite::blocking::SqliteWriter`. `SqliteWriter::open` applies the connection settings of `SqliteDatabase::open`. `sc-runtime-db-sqlx` has no `blocking` feature, because sqlx is async and a blocking wrapper would be sync-over-async.

7. The limits of the SQLite adapter (channel capacity, drain budget, write deadline, reader pool size, busy timeout) are open options with the atm-core values as defaults; the busy timeout keeps this repository's 5 seconds. The SQLite connection settings are applied in `sc-runtime-db-sqlite` and nowhere else.

8. No code of `sc-runtime-db-sqlite` calls `block_on`, and ADR-RUN-0011 holds without an exception. The writer thread waits for work with `blocking_recv` on the `tokio::sync::mpsc` channel and replies over `oneshot`; a blocking caller submits with `try_send`, retries a full channel for one write deadline as atm-core does, and then waits on a `std::sync::mpsc` reply channel with `recv_timeout` for a second one. Inside the 1 ms drain the writer polls with `try_recv` and calls `std::thread::yield_now` between two polls (allowed by ADR-RUN-0011 decision 3); it does not sleep. The producer future of a transaction runs on the caller's task; its transaction handle sends each operation over the transaction's own channel to the writer, or to one reader for a read-only transaction, and awaits each reply. The writer runs one read-write transaction at a time, in a savepoint of its own inside a batch that holds no other request (a stated departure from atm-core, for a caller-driven transaction only): another caller's write request waits in the writer channel and ends at its reply deadline, and a transaction that reaches its own before its savepoint is released is dropped and rolled back. Reply after commit covers a single-row write and a transaction's commit, not an operation inside an open transaction. atm-core drives its writer loop with `block_on`; the port departs from it here, and NFR-DBSQ-0001 measures the result.

9. Each performance item of decisions 2 and 3 has one requirement with a sitr pointer file and a benchmark gate. The SQLite gates run atm-core's harness against atm-core and against sc-runtime on the controlled host and pass when sc-runtime matches or beats atm-core. The mechanisms are requirements and not only the outcomes: REQ-DBSQ-0006 through REQ-DBSQ-0013 each state one as MUST.

10. Generated applications reach each engine through the two adapters. The generated `store-sqlite`, `store-postgres` and `store-mysql` crates no longer hold connection, pool or row read and write code, and the server engine is selected by cargo feature. SQL on the port is built at run time from `StorageRow` and is not checked at compile time. The owner ruled on 2026-12-02 that compile-time-checked `query!` is given up, because the SQL is generated: a generated application holds no `query!` code, no `.sqlx/` data and no `db-prepare` recipe, and has a round-trip test per row type instead (REQ-RUN-0333). Schemas and migrations follow ADR-RUN-0024. The generated adaptor of ADR-RUN-0305 moves rows by reading and writing row types through `Storage<T>` of the two adapters.

11. Layers and edges. Layer 0 is `sc-storage`, `sc-command` and the registry crate `sc-observability-types`. `sc-storage` depends on no workspace crate. `sc-command` depends on `sc-observability-types`, an edge inside layer 0 that exists today and is a stated departure from ADR-RUN-0022 decision 2. Layer 1 is `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-cron`; these three are peers. Layer 2 is the composition root: the generated `daemon` crate, or the embedding application.

   | Crate | Layer | Normal workspace edge | Symbols imported across it | Forbidden normal edges | Allowed dependents |
   |---|---|---|---|---|---|
   | `sc-storage` | 0 | none | none | every workspace crate, `rusqlite`, `sqlx-core` | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron`, composition roots, and any crate that defines a row type |
   | `sc-observability-types` | 0 | none | none | every workspace crate | any crate |
   | `sc-command` | 0 | `sc-observability-types` | unchanged by this record | `sc-storage`, every layer-1 crate | `sc-cron`, composition roots, command crates |
   | `sc-runtime-db-sqlite` | 1 | `sc-storage` | the port items and the schema items of ADR-RUN-0024 | `sc-runtime-db-sqlx`, `sc-cron`, `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` | composition roots |
   | `sc-runtime-db-sqlx` | 1 | `sc-storage` | the same | `sc-runtime-db-sqlite`, `sc-cron`, `sqlx-sqlite` | composition roots |
   | `sc-cron` | 1 | `sc-storage`, `sc-command`, `sc-observability-types` | the async port items, `SchemaSpec`, `UpgradeStep`, `StorageEngine` | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `rusqlite` | `sc-cron-commands`, composition roots |

   The tests that run `CronStorage` on a real adapter are integration tests of `sc-cron` and use a dev-dependency on each adapter. A dev-dependency is not a normal edge and is not in the table. It is an edge between two layer-1 crates, which is a stated departure from ADR-RUN-0022 decision 2: the alternative is one more crate that holds only tests.

12. Supersession. This record supersedes ADR-RUN-0012 in full, including its decision 2 (no shared storage trait) and its decision 7 (open takes a path only). In ADR-RUN-0013 it supersedes three sentences (ADR-RUN-0024 supersedes a fourth): in decision 1, 'It depends on no other workspace crate.'; in decision 3, 'in its own database file. That path is not the application `store-sqlite` file.' and 'Schedule writes do not go through `SqliteWriter`.' The rest of decisions 1 and 3, and decisions 2 and 4 through 7, stay in force. In ADR-RUN-0301 it supersedes the rows 'sqlx feature', 'Default pool' and 'Offline query data' of decision 1 for all three stores, decision 2 (`EngineStore`, `OpenConfig`, `StoreError`, `RowRecord`), and the first two sentences of decision 3, which become: sqlx is a dependency of `sc-runtime-db-sqlx`, and a two-store adaptor depends on the two adapter crates. Decisions 4 through 7 of ADR-RUN-0301 stay in force; under decision 4 each engine's SQL text is built by that engine's own code in `sc-runtime-db-sqlx` (REQ-DBSX-0001). The Alternatives entry of ADR-RUN-0301 that rejects one store crate with a cargo feature per backend gave checked queries as its reason; it does not apply to the run-time SQL of the port. ADR-RUN-0012 amended ADR-RUN-0008 ('The SQLite write actor is `sc-runtime-db-sqlite`') and the ADR-RUN-0301 Alternatives entry on the batched write actor; the first amendment stands with this record as its source, and the second entry is superseded. In ADR-RUN-0307 it supersedes the mention of `EngineStore` and `StoreTarget` in decision 2 and keeps the rule that a write replaces the row with the same identity. In ADR-RUN-0305 it supersedes the second sentence of decision 6, the words 'from the store building blocks' of decision 7, and decision 14. It replaces the storage decisions of the Proposed ADR-RUN-0020 on `integrate/phase-d`, which never became Active.

13. Amendments on activation. An Active statement that conflicts with this record keeps its text until the change that makes this record Active edits it. A search builds the review set. From the repository root:

   ```sh
   awk 'FNR==1{id="(file header)"} /^<!-- run-gh3i draft/{nextfile} /^## (REQ|NFR|ADR)-[A-Z]+-[0-9]+:/{id=$2; sub(":","",id)} /store-sqlite|store-postgres|store-mysql|store-\*|store crate|store building blocks|EngineStore|StoreTarget|OpenConfig|write_rows|migrat|user_version|SCHEMA_VERSION|SqliteWriter|ScheduleStore|rusqlite|sqlx|ADR-RUN-0012|ADR-RUN-0013|ADR-RUN-0301|ADR-RUN-0305/{print FILENAME": "id}' docs/requirements.md docs/architecture.md docs/*/requirements.md docs/*/architecture.md | grep -v -e docs/sc-storage/ -e docs/sc-runtime-db-sqlx/ | sort -u
   ```

   At the parent of this change the command prints 75 lines, one per file and record that names a search term, whatever the record's status.

   A record that only forbids an edge to `sqlx` or `rusqlite` needs no edit. The conflicts known from three reviews were listed, one per line, in a file that the activating change read and deleted. The command finds a record only when the record names a search term. REQ-CRON-0001 and REQ-CRON-0021 conflict without naming one, so the command does not print them; they were in that file from review, and the command is a lower bound for that kind of conflict. The activating change runs the command again, reads every record it prints, and edits each one that conflicts.

14. Questions for the owner. The owner answered Q1 to Q5 on 2026-12-02. REQ-STO-0003, REQ-CRON-0022 and the data step (REQ-STO-0010, REQ-STO-0011, REQ-DBSQ-0016, REQ-DBSX-0003) use the transaction handle's type and the bound on the producer, which no record defined until REQ-STO-0003 recorded them on 2026-12-03 (Q2); they keep the status Proposed until a change makes them Active. An Active statement that uses their items is met when they become Active.

   Q1. Each consumer owns its schema and migrations and uses the library of ADR-RUN-0024.

   Q2. Issue randlee/sc-runtime#240: a key is an ordered list of columns, and that is built now (REQ-STO-0001, REQ-STO-0002). The port keeps `read`, `read_all` and `write` on `Storage<T>`, and `read`, `write`, `insert` and `delete` on the transaction handle. A bounded `read_where`, `count` and `delete` by key are in the contract (REQ-STO-0012; architecture review, 2026-12-02). The operations of atm-core and sc-agent that this set cannot express are listed in `docs/plans/phase-f/storage-design/operation-inventory.md`. The items that would express them are an ordered plan in `extension-plan.md` beside it and are not decided records: a wider filter, `update_where` and `delete_where`, an engine-assigned id returned from an insert, and a per-engine query escape. Consumers are generic over `AtomicStorage` and `Storage<T>`. The transaction handle is the one concrete type `Transaction`, which reaches the adapter through the trait object `TransactionDriver`. REQ-STO-0003 records the transaction handle's type and the bound on the producer (owner, 2026-12-03). Not yet recorded: a blocking form of `AtomicStorage`. REQ-CRON-0020 and REQ-CRON-0021 keep the status Active. The owner decided on 2026-12-03 that the `ScheduleStore` trait is deleted and that the scheduler is `Scheduler<C, J>` over the concrete `CronStorage`; REQ-CRON-0022 supersedes the wording of REQ-CRON-0020 on the `ScheduleStore` seam, and `read_where` and `count` of REQ-STO-0012 serve the bounded schedule query of REQ-CRON-0021. `CronStorage` selects active rows with `IsNull` (REQ-STO-0012).

   Q3. `query!` is given up (decision 10).

   Q4. What a transaction body awaits is the application's concern. The library neither forbids nor enforces a handle-only body. The reply deadline of REQ-DBSQ-0007 is the only bound; a lint warning may come later.

   Q5. Issue randlee/sc-runtime#240: raw query support stays. The kept `SqliteWriter` keeps `execute` and `transaction` over `WriterConn` (REQ-DBSQ-0014). It is a known backdoor beside the typed path.

### Rationale

One trait holds reads and writes because PRD-STO-1 states the contract so; that is a stated departure from the Hexide default of separate read and write ports, and a read-only consumer uses `Storage<T>` too. One port lets the application and cron share a database, a writer and an atomic unit on any engine. The SQLite design is copied from code that is already measured. Postgres and MySQL run concurrent writers in the server, so a pool with serializable transactions is the direct design there. Placing the port below both adapters and every consumer follows ADR-RUN-0022 decision 2.

### Consequences

**Positive:**

- Cron rows live in the application's database, and each cron write is its own transaction.
- No workspace crate reaches storage through `spawn_blocking`.
- An application with SQLite links one SQLite client library.
- The SQLite open policy, the Postgres and MySQL shared code and the cron store each exist once. This closes hexide findings sc-cron F20, F3 and F15, db-sqlite F11 and template F13, F15 and F16.

**Negative:**

- `sc-cron` loses its standalone SQLite store; a consumer of `sc-cron` must also choose an adapter. beads-cache needs a migration of its schedule rows.
- Two crates are added to the published set.
- A transaction body that waits on anything but the transaction handle holds the single writer until its reply deadline. What a body awaits is the application's concern (owner, 2026-12-02).
- The 1 ms drain polls with `try_recv` on a thread with no runtime, which atm-core does not do; if the campaign of NFR-DBSQ-0001 fails for that reason the drain is revisited.
- A cron store operation that today reads on the write connection inside a write transaction must be expressed through the transaction handle.

**Neutral:**

- Store synchronization stays deferred. The adaptor of ADR-RUN-0305 keeps its two patterns and reads and writes through the two adapters.
- `Storage<T>` and `AtomicStorage` take no SQL text. The kept `SqliteWriter` keeps SQL text (decision 14, Q5).
- ADR-RUN-0013 keeps every sentence that decision 12 and ADR-RUN-0024 do not name.
- SQL on the port is not checked at compile time. A generated round-trip test per row type replaces the check (REQ-RUN-0333).
- atm-core has no cron benchmark and no Postgres or MySQL benchmark. NFR-DBSX-0001 compares against the generated stores instead.

### Alternatives Considered

#### Alternative 1: Keep three storage paths

**Description:**

Leave the blocking writer, the cron store and the sqlx stores as they are.

**Pros:**

- No migration.

**Cons:**

- Cron keeps a separate database and a second SQLite open policy.
- Async callers keep `spawn_blocking`.

**Why Rejected:**

It meets neither the single storage contract nor the shared application database.

#### Alternative 2: sqlx for SQLite as well

**Description:**

Implement the SQLite adapter on the sqlx SQLite driver and a pool.

**Pros:**

- One client library family for three engines.

**Cons:**

- Gives up the measured writer: batching, reply after commit and the single write connection.

**Why Rejected:**

The atm-core SQLite writer is the one design the PRD brings in (PRD-STO-3, PRD-STO-4).

#### Alternative 3: A writer channel in front of the sqlx pool

**Description:**

Route Postgres and MySQL writes through one writer task as SQLite does.

**Pros:**

- One write path shape for all engines.

**Cons:**

- Serialises writes that the server already schedules.
- No measurement supports it.

**Why Rejected:**

Not built until a campaign measures it faster than the pool.

#### Alternative 4: Keep the Postgres and MySQL engines in the template

**Description:**

Leave the server-engine code as generated crates.

**Pros:**

- No new published crate.

**Cons:**

- The shared code stays duplicated in every generated application.
- An engine fix needs regeneration.

**Why Rejected:**

It keeps a second copy of one capability (ADR-RUN-0022 decision 5).

### Impact Analysis

**Affected Components:**

`sc-storage` (new), `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` (new), `sc-cron`, `sc-cron-commands`, the generated `store-*`, `store-adaptor*` and `daemon` crates, and the boundary manifests of each.

**Performance Impact:**

Gated by NFR-DBSQ-0001, NFR-DBSQ-0002 and NFR-DBSX-0001.

## ADR-RUN-0024: One schema version and migration library in the storage port

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  
**Decision Date:** 2026-12-02  

### Related Documents

**Requirements:**

- REQ-STO-0007
- REQ-STO-0008
- REQ-STO-0009
- REQ-STO-0010
- REQ-STO-0011
- REQ-DBSQ-0016
- REQ-DBSX-0003
- REQ-CRON-0023

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0006
- ADR-RUN-0022
- ADR-RUN-0301

### Context

ADR-RUN-0023 left open who owns a consumer table's schema and migrations (its question Q1). The owner answered on 2026-12-02: every application owns its schema and migrations; cron is a feature and ships its own; versions are tracked independently per consumer, the way sc-agent does it; the storage core supplies the upgrade strategy and tools, which are schema version tracking, ordered migrations and data migration; and every consumer uses those tools. The owner's words: 'I keep creating the same thing over and over across multiple apps and want it consolidated into reusable libraries.' Three copies exist today. sc-agent (`sc-agent-sqlite` at 7994c8f8) keeps a `schema_versions` table with one row per owner and runs ordered upgrade steps, each guarded by a compare-and-set on the version. atm-core (`atm-storage-rusqlite` at 08db61f) keeps one version row for the whole database and re-runs idempotent schema code. `sc-cron` keeps `PRAGMA user_version`. The generated stores use `sqlx::migrate!` files per engine.

**Problem Statement:**

Each application writes its own schema versioning and upgrade code, the copies differ, and none works on three engines or moves data.

### Decision

1. The storage port gets one schema library. `sc-storage` holds the types `SchemaSpec`, `UpgradeStep` and `StorageEngine`, the functions `register_schema` and `schema_version`, the trait `SchemaDriver`, and the one copy of the code that finds an upgrade path. Each adapter implements `SchemaDriver`, which is only the engine work: read a version, create a schema with its version as one operation, run one upgrade step with its version as one operation. The driver creates `schema_versions` when it is absent.

2. The model is sc-agent's. A database has one table `schema_versions` with one row per schema owner, and the version is text. A consumer gives a schema spec: its owner name, its target version, its create statements and its ordered upgrade steps. Versions are compared for equality only; the order comes from the steps.

3. `register_schema` creates the schema when the owner has no row. It does nothing when the stored version is the target version. Otherwise it finds a complete path of upgrade steps before it changes anything, and returns the new `StorageErrorKind` `SchemaMismatch` when there is none, which covers a stored version that is newer or unknown. It then runs the steps in order. Each creation and each step runs under a registration lock for that owner, reads the stored version again, skips work that another registration finished, and stores the step's end version with a compare-and-set on its start version. The shared table `schema_versions` is created under a second lock that belongs to no owner, and a lock that is not obtained within the lock wait returns the kind `Timeout`. The lock is the single writer on SQLite, an advisory lock on Postgres and a named lock on MySQL.

4. Statements are SQL text and are given per engine, in the spec. An adapter runs the statements of its own engine and refuses a spec that has none for it.

5. An upgrade step may carry a data step: a producer that runs with the transaction handle, after the step's statements and in the transaction that stores the step's end version. This is how a consumer moves existing data, such as JSON output, into tables. A data step is async; the blocking `register_schema` refuses a path that has one until a blocking transaction exists.

6. On SQLite and Postgres one step commits as a whole. MySQL commits each schema statement when it runs; there the version is stored after the last statement, a failed step leaves the start version and returns the code `DBSX.SCHEMA_STEP_INCOMPLETE`, the next registration runs that step again from its first statement, and the consumer's MySQL statements must be safe to run again.

7. The library holds no consumer's schema. `sc-cron` exports its schema spec with the owner `sc-cron`; the composition root registers each consumer's spec at start. `sc-cron` stops creating its table and stops using `PRAGMA user_version`.

8. `register_schema` has an async form and a blocking form, in the folders of ADR-RUN-0023 decision 6. `sc-runtime-db-sqlx` has the async form only.

9. This record answers Q1 of ADR-RUN-0023. It supersedes the 'Migrations' row of ADR-RUN-0301 decision 1 (`sqlx::migrate!`) and the sentence 'The crate creates that table' of ADR-RUN-0013 decision 3; both are edited in the change that makes this record Active. The owner answered Q2, Q3 and Q5 of ADR-RUN-0023 separately, and the generated migration files go with Q3. The data step uses the transaction handle, and the way `register_schema` takes its driver is a signature question; both are provisional until the items that ADR-RUN-0023 decision 14 lists as not yet recorded are recorded. No blocking data step is defined, because no record defines a blocking transaction yet.

10. Not decided here: how atm-core and sc-agent move their existing databases onto this library, and how an existing `sc-cron` database with `PRAGMA user_version` gets its first `schema_versions` row. Each is a migration of that consumer and needs its own record. Also not decided: whether `sc-cron` keeps its structural check of the schedule table beside the version check (NFR-CRON-0002), and which schema owner creates the shared remote tables of REQ-RUN-0314.

### Rationale

sc-agent's model already gives independent versions per consumer and a refusal before any change, and it is the model the owner named. Putting the path search in the port crate and the engine work in the adapters follows ADR-RUN-0022: one capability, one copy. Statements per engine keep ADR-RUN-0301 decision 4.

### Consequences

**Positive:**

- A consumer writes a schema spec and no version or upgrade code.
- A SQLite application has one path to the database for schema statements and rows.
- A consumer table gets its constraints from the consumer's create statements, which `StorageRow` cannot state.

**Negative:**

- A consumer that supports three engines writes its statements three times.
- A MySQL upgrade step is not atomic.
- The generated stores lose `sqlx::migrate!` and its migration files.
- `sc-storage` gains items that carry SQL text, which `Storage<T>` and `AtomicStorage` do not.

**Neutral:**

- No downgrade exists. A stored version that is newer than the target is refused.
- `SqliteWriter` keeps SQL-text `execute` (ADR-RUN-0023 decision 14, Q5); schema statements do not need it.

### Alternatives Considered

#### Alternative 1: Each consumer keeps its own migration code

**Description:**

Cron keeps `PRAGMA user_version`, generated stores keep `sqlx::migrate!`.

**Pros:**

- No new library.

**Cons:**

- The owner named this duplication as the problem.
- Two SQLite paths remain in one application.

**Why Rejected:**

The owner ruled that every consumer uses the core's tools.

#### Alternative 2: One version for the whole database

**Description:**

atm-core's model: one version row and idempotent schema code.

**Pros:**

- Simplest table.

**Cons:**

- Consumers that share a database cannot release schema changes independently.

**Why Rejected:**

The owner asked for independent versions per consumer.

#### Alternative 3: Generate the schema from `StorageRow`

**Description:**

The row description carries column types and constraints, and the adapter writes the statements.

**Pros:**

- One description for three engines.

**Cons:**

- The port grows a type system.
- Changes over time and data moves are still unsolved.

**Why Rejected:**

It does not give ordered migrations or data migration, which the owner asked for.

### Impact Analysis

**Affected Components:**

`sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron`, and the composition root of each generated application.

**Performance Impact:**

None on the read and write paths. Registration runs once at start.

---

## ADR-RUN-0025: The stop domain reads grace and cleanup time from an injected clock

**Status:** Proposed  
**Version:** 1.0.0  
**Decision Date:** 2026-12-03  
Source: the owner's stop-clock decision of 2026-12-03: "include an injectable clock for testing, the real clock in production; the stop-clock work is in 0.5.0."  
Amends: [ADR-RUN-0018](architecture.md) (the shared real stop clock)  

### Context

ADR-RUN-0018 and REQ-CRON-0020 give owned shutdown two absolute
`std::time::Instant` deadlines, grace (G) and cleanup (K). The stop domain is
the code that compares the current time with G and K. Today it reads the real
clock, which is the host's monotonic time, `std::time::Instant::now`, and
ADR-RUN-0018 states that this stop clock is independent of the schedule
`ManualClock`. The problem is that a test cannot move stop time: the test of
grace expiry on the cooperative SQLite path sets real deadlines of 25 ms and
50 ms and waits for them, so its result depends on how fast the host runs.
The forces are: a test of grace expiry must be able to advance time instead
of waiting for it; production shutdown must still be bounded by real elapsed
time; and the deadline contract of ADR-RUN-0018 (absolute G and K, equal
deadlines valid, T=0 cancels immediately) must stay as it is.

### Decision

1. The stop domain reads the time for its grace and cleanup deadlines from an
   injected clock. An injected clock is a clock that is passed to the stop
   domain, in place of a clock the stop domain reads from the host itself.
2. Production injects the real clock.
3. A test injects a clock that the test controls.
4. The injected clock of the stop domain is the same `Clock` value that the
   scheduler gets, passed as one argument. `Clock` is the clock trait of
   `sc-cron`. The scheduler is the component of `sc-cron` that runs schedules
   when they are due.
5. This change is part of release 0.5.0.
6. Everything else in ADR-RUN-0018 is unchanged.

### Rationale

The owner decided it in the words quoted under Source. With stop time read
from an injected clock, a test advances its clock past a deadline and checks
the expiry without waiting. Production injects the real clock, so shutdown in
production is bounded by real elapsed time as before.

### Consequences

The test of grace expiry is decided by advancing a clock, with no real wait
and no real time budget. Production behaviour does not change. The costs are:
the code that builds the stop domain must be given a clock, so its
constructor changes and every caller of it changes with it; every place in
the stop domain that reads `std::time::Instant::now` or waits on a Tokio
timer must go through the injected clock, and one place left on the host
clock makes a test under a controlled clock wait in real time; and a test
that injects its own clock shows what happens at a deadline but does not
measure real elapsed time. One exception stays on the real clock: the real-time
backstop that the host keeps around Monty interpreter execution, and the
classification of a timeout by host time, read the real clock. Monty enforces
`max_feed_duration` on its own execution clock, and the `TimeoutError` it raises
carries nothing that lets the host tell it from a `TimeoutError` a script raises
itself, so without the backstop an endless feed is reported as `HOST_RAISED`
instead of `TimedOut`. The controller, shutdown and SQLite expiry deadlines read
the injected clock.

### Alternatives Considered

- Keep the real stop clock of ADR-RUN-0018 and prove propagation with a
  test-only forced expiry. Rejected because the test of grace expiry still
  waits on real deadlines of 25 ms and 50 ms, and the owner decided for an
  injectable clock.
- Leave the stop-clock change out of release 0.5.0 and keep the real-clock
  tests. Rejected because the owner kept those tests only until an injectable
  clock exists, and decided on 2026-12-03 that the change is in 0.5.0.

### Related Documents

- [ADR-RUN-0018](architecture.md): amended by this ADR
- [REQ-CRON-0020](sc-cron/requirements.md): the grace and cleanup deadlines

## ADR-RUN-0026: One public Spawner port in sc-cron with an async and a sync entry point

**Status:** Proposed  
**Version:** 1.0.0  
**Decision Date:** 2026-12-03  
Source: the owner's decision of 2026-12-03 15:42 on the shape of the sc-cron Spawner port (decision bead run-7y72.dec.26): one public trait `Spawner`, held by `Scheduler` beside the `Clock`, with the default `SystemSpawner`.  

### Context

`sc-cron` starts child processes and reads the host's working directory and executable lookup directly, in the code of the Python hook, the Monty host adapters and the process supervisor. A test of those paths cannot replace the real child process, because no port stands between the code and the host. The owner ruled on 2026-12-01 that a new port is new public API. A public port needs a record first, and this ADR is that record.

Definitions used in this ADR:

- `Spawner` is the trait of `sc-cron` through which `sc-cron` starts a child process and reads the host's working directory and executable lookup.
- `Scheduler` is the component of `sc-cron` that runs schedules when they are due.
- `Clock` is the clock trait of `sc-cron`. `Scheduler` already holds one `Clock`.
- `SystemSpawner` is the `Spawner` that starts real child processes on the host.
- A consumer is an application that embeds `sc-cron`.
- `ChildSpec` is the `sc-cron` value that describes what to run: a program, its arguments, its working directory, its input and its environment.
- `Captured` is the `sc-cron` value that a run returns: the child's status and its output, or, when the run's `expiry` completed first, the output read so far with no status.
- `cap` is the number of bytes that a run keeps from each output pipe.
- `expiry` is the value that a run waits on to learn that its time is up; when it completes before the child ends, the run kills the child's whole process group or job and reaps it.
- The Monty blocking driver is the child driver in `monty_compose` that the Monty host adapters share and that runs on the blocking feed thread.
- A site is a call in `sc-cron` that starts a child process, resolves a program to a path, reads the working directory, or starts the reap timer, and that `Spawner` takes over.

[ADR-RUN-0013](architecture.md) decision 4 is Active. It says that the Monty host adapters share the Monty blocking driver and do not call the async `process::supervise` from the blocking feed thread, and that they do not introduce a `block_on` bridge. A single async method therefore cannot serve the Monty blocking driver. The forces are: a consumer must be able to supply its own `Spawner`; a test must be able to replace real child processes; and the rule of ADR-RUN-0013 decision 4 must stay true.

### Decision

1. `sc-cron` has one public trait `Spawner`.
2. `Spawner` is public because a consumer supplies it.
3. `Scheduler` holds one `Spawner` beside its `Clock`.
4. The `Spawner` that `Scheduler` holds by default is `SystemSpawner`.
5. `Spawner` has an async method `run(&self, spec: &ChildSpec, cap: usize, expiry) -> io::Result<Captured>`.
6. `Spawner` has a method `cwd(&self) -> io::Result<PathBuf>`.
7. `Spawner` has a method `resolve(&self, program: &Path) -> io::Result<PathBuf>`.
8. `Spawner` has a synchronous entry point for the Monty blocking driver.
9. Each of these sites goes through `Spawner`: the working-directory read, the two program resolutions and the call of `supervise_inner` in `hook.rs`; the four host-call sites in `monty_host.rs`; the two sites in `monty_compose.rs`; and the three spawn sites and the reap timer in `process.rs`.

### Rationale

The owner accepted the list of decision 5 through decision 7 and the default of decision 4 on 2026-12-03. A consumer supplies a `Spawner` of its own, so the trait is public. A test that supplies a `Spawner` replaces real child processes. ADR-RUN-0013 decision 4 keeps the Monty blocking driver off the async `process::supervise`, so `Spawner` has a synchronous entry point as well as `run`.

### Consequences

A consumer or a test can replace every site with one value. The first cost is that a public trait is public API: a change to its methods is a change to the API of `sc-cron`. The second cost is that every site now depends on `Spawner`, so the sites must change with it. The third cost is that `Spawner` has two entry points, async and synchronous, and a `Spawner` of a consumer must supply both. The decision leaves the name and the signature of the synchronous entry point, and the type of `expiry`, open; they are set by the owner before the code is written.

### Alternatives Considered

- One trait with the single async `run`, `cwd` and `resolve`, as in the planner's first recommendation. Rejected because ADR-RUN-0013 decision 4 forbids calling the async `process::supervise` from the Monty blocking feed thread, so the Monty blocking driver cannot use it.
- Leave the Monty blocking driver outside the port. Rejected because the owner's decision requires this ADR to state a synchronous and an asynchronous entry point.
- A crate-private trait. Rejected because a consumer supplies the `Spawner`, and a consumer cannot name a crate-private trait.

### Related Documents

- [ADR-RUN-0013](architecture.md): decision 4 binds the Monty blocking driver
- [ADR-RUN-0025](architecture.md): names the `Clock` trait of `sc-cron`
- [REQ-CRON-0018](sc-cron/requirements.md): the public child-process supervisor
