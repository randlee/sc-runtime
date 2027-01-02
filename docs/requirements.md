# sc-runtime Requirements

**ID Range:** REQ-RUN-0001 through REQ-RUN-0715; NFR-RUN-0001 through NFR-RUN-0010
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

---

Repo-level requirements for `sc-runtime`. They are extracted from
[`sc-runtime-design.md`](sc-runtime-design.md) (final input for sprint planning,
2026-09-19). Each requirement states its facts in full, so it can be read
without that document.

Crate-level requirements live beside each crate's architecture:

| Crate | Requirements | Architecture |
|---|---|---|
| `sc-config` | [requirements](sc-config/requirements.md) | [architecture](sc-config/architecture.md) |
| `sc-transport` | [requirements](sc-transport/requirements.md) | [architecture](sc-transport/architecture.md) |
| `sc-command` | [requirements](sc-command/requirements.md) | [architecture](sc-command/architecture.md) |
| `sc-runtime` | [requirements](sc-runtime/requirements.md) | [architecture](sc-runtime/architecture.md) |
| `sc-cron` | [requirements](sc-cron/requirements.md) | - |

## Product purpose

Every SC project that needs a local service has so far hand-assembled the same
stack (Tokio, Axum, an MCP server, a Clap CLI, SQL) slightly differently.
`sc-runtime` removes that work without acquiring opinions about what a project
does. It is a `cargo-generate` template plus four small, independently
published library crates. A new project supplies an answers JSON file (written
by hand, by an agent, or by a Wyvern wizard) and gets a compiling workspace with
one example operation reachable from REST, MCP and the CLI.

Three principles decide what belongs here:

1. **The framework instantiates, the project wires.** `sc-runtime` builds the
   parts and hands them over. What routes do, which store they touch and what
   data moves where are project decisions in ordinary Rust.
2. **Thin template, versioned crates.** Generated code cannot be upgraded after
   birth; a dependency can. Anything that should improve across all projects
   lives in a published crate; anything a project will edit lives in the
   template.
3. **Standardise below the application layer with general code, not extra
   requirements.** A requirement is admitted only if it results in less code.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-RUN-0001 through REQ-RUN-0005 | Repository | - |
| REQ-RUN-0101 through REQ-RUN-0103 | Spike: verifying the design's open facts | The design marks several facts as "Verify": they are believed true but nothing may be planned around them until a throwaway spike proves them. These requirements define that spike. |
| REQ-RUN-0201 through REQ-RUN-0206 | End-to-end behaviour | These are properties of the assembled system. No single crate can satisfy one alone, so they close in integration sprints. |
| REQ-RUN-0301 through REQ-RUN-0331 | Template | The template is what a project owns and edits after generation. It is kept thin: it contains the example operation and the wiring, and nothing that should improve across projects. REQ-RUN-0313 through REQ-RUN-0325 are the generated store adaptor. REQ-RUN-0326 is the database layout of a new application. REQ-RUN-0327 and REQ-RUN-0328 are schema and trait pairing. REQ-RUN-0329 is the crates.io package name. REQ-RUN-0330 places row structs in the schema crate. REQ-RUN-0331 is the general database command surface. |
| REQ-RUN-0401 through REQ-RUN-0403 | Answers contract | - |
| REQ-RUN-0501 through REQ-RUN-0503 | Driver | - |
| REQ-RUN-0601 through REQ-RUN-0603 | Wizard | - |
| REQ-RUN-0701 through REQ-RUN-0706 | Release | - |
| REQ-RUN-0707 through REQ-RUN-0708 | Errors through `sc-error` (phase-m) | - |
| REQ-RUN-0709 | Generated CLI maps failures through `sc-error-cli` (phase-m) | - |
| REQ-RUN-0710 through REQ-RUN-0712 | Split from REQ-RUN-0202 (phase-m) | - |
| REQ-RUN-0713 through REQ-RUN-0715 | Template adoption, error-code docs and upgrade notes for `sc-error` (phase-m) | - |
| NFR-RUN-0001 through NFR-RUN-0010 | Non-functional requirements | - |

## Out of scope for v0.1

Recorded so a sprint plan leaves them out deliberately. Each would add code, so
each waits until a project asks for it.

| Item | Status |
|---|---|
| Database layouts other than SQLite-only | accepted when that layout's store crate exists ([REQ-RUN-0326](requirements.md)); v0.1 generates SQLite only |
| `store-mysql` | when the first project needs it |
| SQL Server | never; sqlx has no driver |
| SQLite batched write actor inside template `store-sqlite` | forbidden; that crate stays the sqlx two-pool store ([ADR-RUN-0301](architecture.md) points 1–7) |
| SQLite adapter `sc-runtime-db-sqlite` of the storage port `sc-storage` | phase `g`; one of two adapters of one contract ([ADR-RUN-0023](architecture.md)) |
| `sc-cron` | phase `h`; thin async scheduler over `sc-invoke` and the `sc-storage` traits ([ADR-RUN-0025](architecture.md)) |
| `tracing` bridge into `sc-observability` | undecided |
| Bearer token for TCP; Origin and Host checks on `/mcp` | ideas only; relevant only on TCP |
| Surface snapshots and adapter-drift tooling | owned by sc-lint |
| `sc-lint create` driver step | added when sc-lint ships that command |
| `sc-config` reload, change notification, async interop | later, possibly `sc-config-tokio` |
| stdio MCP clients | a stdio-to-HTTP shim is a later option |
| A virtual machine definition, colima configuration or provisioning scripts for daemon-process tests | not built in v0.1, in this repository or in the template; the safety rule remains in [NFR-RUN-0010](requirements.md), while generated-project wording is deferred with [REQ-RUN-0311](requirements.md) |
| Forwarding inside the sc-runtime crates, a replication mechanism, an outbox, or a routing policy | the crates do not do it; the generated consumer adaptor moves rows, including a cache ([ADR-RUN-0305](architecture.md)) |
| A query layer portable across database backends | never; each store crate has one fixed backend |
| Web-application features: HTML templating, sessions, user authentication | never; this is not a web-app framework |
| Adopting an existing scaffold (loco-rs, rust-web-app, axum-postgres-template) | never; none has the daemon plus thin-client split, so they stay pattern references |
| Generating the prototype set of example repositories and handing it to the sc-lint team | first step after the MVP |
| Updating the sc-ai-cli Rust `.j2` templates to match this template | after the MVP, after `store-postgres` |
| Migrating atm-core onto the four crates | stretch goal after the MVP; also when its write actor would be ported back |

---

## REQ-RUN-0002: Each crate is an independent deliverable

**Status:** Active  
**Version:** 0.5.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it).

Amended 2026-12-27 (owner, phase-m, ANC-006): the scope widens from the
published runtime crates to every published sc-runtime crate: `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`.

Amended 2026-12-23 in phase-l (ruling pyr 1, [ADR-RUN-0034](architecture.md)):
`sc-script` becomes a published crate. Version 0.2.0 is the first numbered
version of this record. The packaging metadata obligations move to
[REQ-RUN-0394](requirements.md), the publication obligations to
[REQ-RUN-0395](requirements.md) and the licence obligations to
[REQ-RUN-0396](requirements.md) (owner ruling pyr, 2026-12-23); this record
keeps the standalone build.

This requirement applies to each published sc-runtime crate (list above). Before phase-m it applied to `sc-config`,
`sc-transport`, `sc-command` and `sc-runtime` (Phase A), `sc-cron` (Phase B)
and `sc-script` (phase-l), each under `crates/<crate>/`. `sc-runtime` is the
assembly crate: it is the only one of the four library crates (`sc-config`,
`sc-transport`, `sc-command` and `sc-runtime`) that MAY depend on the other
three. `sc-config`, `sc-transport` and `sc-command` are the standalone crates. Each crate builds and passes its own tests when selected alone. The root
`just test` recipe and its command list are owned by
[REQ-RUN-0004](requirements.md).

**MUST statements:**

- Each published sc-runtime crate MUST pass `cargo test -p <crate>` with its default cargo features.

**MUST NOT statements:**

- A standalone crate MUST NOT have a normal dependency on another of the four library crates.

### Rationale

`sc-config` (configuration), `sc-transport` (a local daemon and CLI pair) and
`sc-command` (a JSON-first response envelope) are useful to programs that are
not sc-runtime daemons and do not use the template, so each must stand alone.
Independence also means any crate can move to its own repository later without
an API change, and lets a CLI depend on `sc-transport` and `sc-command` without
pulling in the daemon's dependencies.

### Success Criteria

1. For each published sc-runtime crate, `cargo test -p <crate>` with no feature
   flags exits 0 from a clean checkout.
2. For each `<crate>` of `sc-config`, `sc-transport` and `sc-command`,
   `cargo tree -p <crate> -e normal --prefix none` prints no line beginning
   with `sc-config `, `sc-transport `, `sc-command ` or `sc-runtime ` (the
   name followed by a space) other than the line of `<crate>` itself. For
   `sc-transport` and `sc-command` the same holds with `--features server`
   added.

## REQ-RUN-0003: Generated projects depend on published versions

**Status:** Active  
**Version:** 0.5.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it).

Amended 2026-12-27 (owner, phase-m, ANC-006): the labelled statements below
apply to every published sc-runtime crate: `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`.

Amended 2026-12-23 in phase-l (ruling pyr 2, [ADR-RUN-0034](architecture.md)):
a rendered `sc-script` dependency follows the same rule as the other runtime
crates, and the numbered obligations are restated as the labelled statements
below. Version 0.2.0 is the first numbered version of this record.

"Generated project" means the Cargo workspace that `cargo generate` renders
from `template/`. "The four crates" means `sc-config`, `sc-transport`,
`sc-command` and `sc-runtime`.

1. Every `Cargo.toml` rendered into a generated project that depends on one
   of the four crates MUST name it by a crates.io version requirement (a
   `version = "..."` key or the bare-string form).
2. The source of the four crates MUST NOT be copied into a generated project.
3. A rendered `Cargo.toml` MUST NOT contain a `path = ...` dependency on any
   of the four crates in a dependency table (`[dependencies]`,
   `[dev-dependencies]`, `[build-dependencies]`, `[workspace.dependencies]`
   or a `[target.*]` form of these). This obligation does not apply to a
   `[patch.crates-io]` table, whose entries are normally `path` or `git`
   entries. (Path dependencies between the generated project's own crates,
   such as `daemon` on `service`, are unaffected.)
4. Before a crate's first crates.io publish, and when testing unreleased
   crate changes, the dependency MAY instead be satisfied by a
   `[patch.crates-io]` entry or by a git dependency on a tag of
   `https://github.com/randlee/sc-runtime`. The version requirement in
   obligation 1 stays in place when a `[patch.crates-io]` entry is used. When
   the git form is used, the dependency names the repository URL and a `tag`
   in place of the version requirement.
5. Which generated crate depends on which of the four crates is not stated
   here. It is owned by [REQ-RUN-0301](requirements.md), which holds the
   dependency table of the generated workspace.

The Phase B continuation extends this requirement to the fifth published
crate, `sc-cron`: when the generated daemon enables its optional `cron`
feature, every rendered dependency on `sc-cron` MUST retain a crates.io
version requirement. Checkout validation MAY satisfy that requirement with
the same `[patch.crates-io]` mechanism above; release-mode generation MUST
resolve all five crates from the registry without a path or git override.

The phase-l amendment extends this requirement to `sc-script`: when the
generated project enables script endpoints, every rendered dependency on
`sc-script` MUST carry a crates.io version requirement. Checkout validation
MAY satisfy it with the same `[patch.crates-io]` mechanism; release-mode
generation resolves `sc-script` from the registry, as it does the other
published runtime crates.

Open question: who writes the `[patch.crates-io]` entry in the pre-publish case
(a template option, the driver `scripts/new_project.py`, or the CI workflow)
is not decided. The same undecided mechanism is what would let template CI
build a generated project against the crates of the checkout under test
([REQ-RUN-0701](requirements.md)).

Open question: the form of the version requirement (for example caret on the
minor version) is not decided.

**MUST statements:**

- Every dependency on a published sc-runtime crate in a rendered `Cargo.toml` that is not a git dependency on a tag of `https://github.com/randlee/sc-runtime` MUST carry a crates.io version requirement.
- Release-mode generation MUST resolve every published sc-runtime crate from crates.io.

**MUST NOT statements:**

- A generated project MUST NOT contain a copy of the source of a published sc-runtime crate.
- A dependency table of a rendered `Cargo.toml` MUST NOT hold a `path` dependency on a published sc-runtime crate.

### Rationale

Generated code cannot be upgraded after it is created; a versioned dependency
can, with `cargo update`. A path dependency or a copy of the crate source
inside each project would mean every fix has to be re-applied by hand in
every project. Everyone who owns a generated project is affected.

### Success Criteria

1. For every answers file in `wizard/fixtures/`, render the project and
   inspect every rendered `Cargo.toml`: each dependency on `sc-config`,
   `sc-transport`, `sc-command` or `sc-runtime` has a version requirement,
   or, where the git form of obligation 4 is in use, a `git` URL of
   `https://github.com/randlee/sc-runtime` with a `tag`.
2. In the same rendered files, `grep -n 'path *='` finds no line belonging
   to a dependency on any of the four crates outside a `[patch.crates-io]`
   table.
3. The rendered project contains no directory named `sc-config`,
   `sc-transport`, `sc-command` or `sc-runtime`.
4. A release-mode render with generated feature `cron` names `sc-cron` by
   version, contains no path/git override for any of the five crates, and
   resolves all five from the registry.
5. A release-mode render with script endpoints enabled names `sc-script` by
   version in every rendered `Cargo.toml` that depends on it, contains no
   path/git override for `sc-script`, and resolves it from the registry.

## REQ-RUN-0004: Root `just test` runs the test command list

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-09-19
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

Amended 2026-12-23 in phase-l: split by concern (ruling pyr B). The recipe
definitions moved to [REQ-RUN-0388](requirements.md), the `just lint` contents to
[REQ-RUN-0389](requirements.md) and the workflow routing to
[REQ-RUN-0390](requirements.md). Item 6, the sc-script pytest suite, was added (ruling R11). Version 0.2.0 is the first
numbered version of this record. Version 0.3.0 (amended 2026-12-23 in phase-l,
ruling pyr 3) corrects the rationale's item number for the sc-script pytest suite to item 6.

The `just test` list is decided in this document; the sc-runtime design names
only the recipe.

1. `cargo test --workspace --exclude sc-cron` (sc-cron is tested by item 2; this item also tests `monty-invoke`).
2. `cargo test -p sc-cron` with default features.
3. `cargo test -p sc-config`, `cargo test -p sc-transport`,
   `cargo test -p sc-command` and `cargo test -p sc-runtime`, each with
   default cargo features. These are needed because `cargo test --workspace`
   builds `sc-transport` and `sc-command` once with their `server` feature
   on (`sc-runtime` enables it, and cargo unifies features across the
   packages it builds together), so it never tests their default-feature
   build.
4. `cargo test -p sc-transport --features server` and
   `cargo test -p sc-command --features server`.
5. The generator contract tests under `tests/unit/`.
6. The pytest suite under `crates/sc-script/python`.

**MUST statements:**

- `just test` at the repository root MUST run every command of the `just test` list.
- `just test` MUST exit non-zero when any command of the `just test` list fails.

### Rationale

Every SC repository exposes the same base `just` commands so that agents, CI
and people use one vocabulary; one `just test` that runs every suite means a
green local run predicts a green CI run. Item 6 adds the sc-script Python
helper suite (ruling R11). The former item 6, `cargo test -p sc-cron --features monty`,
was removed on 2026-12-23 as stale: sc-cron has no `monty` feature
([REQ-CRON-0112](sc-cron/requirements.md)), and `monty-invoke` is tested by item 1. The rule that the recipe names `lint` and `test`
are never renamed or aliased was dropped from this record because
[REQ-RUN-0307](requirements.md) statements 3 and 4 own it.

### Success Criteria

1. `just test` exits 0 on a clean checkout of the default branch.
2. Introducing a failing unit test in any workspace crate makes `just test`
   exit non-zero; introducing a failing test under `tests/unit/` does the
   same; introducing a failing test under `crates/sc-script/python` does the
   same.
3. Introducing, in `crates/sc-command`, a failing test gated with
   `#[cfg(not(feature = "server"))]` makes `just test` exit non-zero, and so
   does a failing test gated with `#[cfg(feature = "server")]`. This shows
   both feature configurations are tested.

## REQ-RUN-0005: Boundary manifests encode the crate edge table


**Status:** Active  
**Version:** 0.13.0
**Last Updated:** 2027-01-01

2026-10-31 amendment: ADR-RUN-0017 permits exactly cron -> command
(defaults off/no features). All five SDK normal/build
closures must exclude full logger/OTLP by resolved identity, including aliases
and transitive edges. Direct-depth normal-only checks below are historical
minimum checks and no longer sufficient proof. All tool-crate exclusions remain
([REQ-RUN-0382](staging/REQ-RUN-0382/requirements.md)).

### Requirement Statement

Amended 2027-01-01 (bead run-phase-o.2): the `sc-ai` row is added to the third-party table, stated from `crates/sc-ai/Cargo.toml` at the bead's base commit `b030e99`, not the phase base commit.

Amended 2026-12-31 (phase-n D14, ADR-AI-0001): the `sc-ai` row is added, and `sc-ai` joins the `allowed_dependents` of `sc-invoke`, `sc-storage` and `sc-command`. The database adapters gain no `sc-command` edge (D14.1).

Amended 2026-12-27 (phase-m pass 4, decision D41): the citation of superseded REQ-DBSQ-0001 is removed; this item states the third-party list of `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script` and `sc-runtime-desktop`.

Amended 2026-12-27 (phase-m pass 3): the `server`-feature row cites NFR-TRN-0007 and NFR-TRN-0008, split from NFR-TRN-0001 (D25).

Amended 2026-12-27 (phase-m pass 2): the `sc-config-py` third-party list is owned by NFR-CFGPY-0003, which replaces the former reference to NFR-CFGPY-0001.

Amended 2026-12-27 (owner, phase-m, ANC-004, ANC-006, ANC-009, ANC-011): the edge `sc-command` -> `sc-error-http` is added, and `sc-error` is a dependency of every published crate. Amended 2026-12-27 (phase-m, architect decisions D7 and D12): the edges `sc-config-py` -> `sc-error-py` and `sc-script` -> `sc-error-py` are added, `sc-error` is added to the `sc-invoke` row, and the `sc-error-http` row is removed, because the extension modules are not workspace members. Amended 2026-12-23 in phase-l (version 0.5.0, ruling pyr 4): success criterion 1
now lists the same `allowed_dependents` as the paragraph below, including the
`sc-script` edges added under [ADR-RUN-0034](architecture.md). Amended 2026-12-24 (version 0.7.0, architect ruling, pyr): `sc-script` depends only on `sc-command`, `monty-invoke` and optional `pyo3`; its `sc-storage` and `sc-observability-types` edges are removed, matching ADR-RUN-0034 and ADR-RUN-0004. Amended 2026-12-24 (architect ruling, pyr, plan gate run-phase-l.32): `sc-invoke`, `sc-config` and `sc-transport` are listed as forbidden for `sc-script`.

This requirement is decided in this document; the sc-runtime design does not
state it. Split on 2026-12-19 (phase-j, run-phase-j.56) by concern: this record
keeps the edge table and the `allowed_dependencies` rule; the manifests'
presence and contents moved to [REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md),
the production tool-crate exclusion to [REQ-RUN-0382](staging/REQ-RUN-0382/requirements.md),
and the `just lint` run to [REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md).

The edge table owns the edges among all workspace library crates and the
forbidden edges. [ADR-RUN-0003](architecture.md) and the crate graph in
`docs/architecture.md` mirror it:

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
| `sc-invoke` | none; its dependencies are crates.io only (`async-trait`, `process-wrap`, `sc-error`, `serde`, `serde_json`, `tokio`, `tokio-util`). Allowed dependents: `sc-cron`, `monty-invoke`, `sc-ai` | none declared (`forbidden_edges = []` in `boundaries/sc-invoke/sc-invoke.toml`) |
| `monty-invoke` | MUST: `sc-invoke` ([ADR-RUN-0025](architecture.md)) | none declared (`forbidden_edges = []` in `boundaries/monty-invoke/monty-invoke.toml`) |
| `sc-script` | MUST: `sc-command` and `monty-invoke`; extension module `sc-error-py` (D12); optional `pyo3` ([ADR-RUN-0034](architecture.md)) | `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-runtime`, `sc-cron`, `sc-storage`, `sc-observability-types`, `sc-invoke`, `sc-config`, `sc-transport`. Python runs embedded through the optional `pyo3` dependency (ADR-RUN-0034, amended 2026-12-24 by the owner, embedded Python) |
| `sc-runtime-desktop` | MUST: `sc-transport` and `sc-command` with default features; crates.io `tauri` 2. Allowed normal dependent: the generated `desktop` crate only; the generated `daemon` crate takes it as a dev-dependency (ADR-RUN-0303 point 9) | `sc-runtime` as a normal dependency (a dev-dependency for its tests is permitted) |
| `sc-ai` | MUST: `sc-invoke`, `sc-storage` and `sc-command` ([ADR-AI-0001](sc-ai/staging/ADR-AI-0001/architecture.md)). No workspace crate depends on `sc-ai` | none declared |

The extension modules `sc-error-http`, `sc-error-cli` and `sc-error-py` are
not workspace members (D7, ANC-011). Each is a self-contained crate folder
with its own workspace, so it has no row of its own and no boundary manifest;
an edge to one of them appears only in the depending crate's cell.

`sc-observability-types` is an allowed dependency of `sc-command`,
`sc-runtime` and `sc-cron`; `sc-runtime` and `sc-cron` import the temporary command
contract and direct canonical values under ADR-RUN-0017. The full `sc-observability` runtime remains forbidden in
every library crate.

The table lists the full forbidden-edge policy. Manifest `forbidden_edges`
list only workspace-member targets in that lint tree; crates.io names use
criterion 2 `cargo tree` checks. sc-lint 0.8.0 cannot fail a crates.io edge,
so b-13's types-only rule is measured with direct-depth `cargo tree` checks
for `sc-runtime` and `sc-cron`; each may print `sc-observability-types ` but
must print no direct `sc-observability ` or `sc-observability-otlp ` line.
`allowed_dependents` is `sc-config-py` only for `sc-config`; it is empty for
`sc-ai`, `sc-config-py`, `sc-runtime`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron` and `sc-script`; it is `sc-script` for `monty-invoke`; it is `sc-cron`, `monty-invoke` and `sc-ai` for `sc-invoke`, and `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron` and `sc-ai` for `sc-storage` (amended 2026-12-07, phase-h; `sc-script` added 2026-12-23, phase-l, and removed 2026-12-24, ADR-RUN-0034; `sc-ai` added 2026-12-31, phase-n D14); it is `sc-runtime` and
`sc-runtime-desktop` for `sc-transport`, and `sc-runtime-desktop` plus, temporarily
under ADR-RUN-0017, runtime+cron, plus `sc-script` and `sc-ai`, for `sc-command` (`sc-runtime-desktop` amended 2026-12-19, phase-j, ADR-RUN-0003 0.2.0). The edge `sc-runtime` -> `sc-config` is absent, so it is not an
`allowed_dependents` entry and it is a `forbidden_edges` entry
`sc-runtime -> sc-config`. The measurement is the sprint a-1 evidence record
for the other edges, and sprint a-5 for this absent edge.

This item does not list the third-party crates each crate may depend on.
Each list is owned by that crate's own requirement:
[NFR-CFG-0002](sc-config/requirements.md) for `sc-config`,
   [NFR-CFGPY-0003](sc-config-py/requirements.md) for `sc-config-py`,
   [NFR-TRN-0001](sc-transport/requirements.md) for `sc-transport`,
   [NFR-CMD-0001](sc-command/requirements.md) for `sc-command`,
   [NFR-RT-0003](sc-runtime/requirements.md) for `sc-runtime`,
   [NFR-CRON-0003](sc-cron/requirements.md) for `sc-cron`.
No record owns a third-party list for the crates below, so this item states
each one (decision D41): the crate's third-party `[dependencies]` in its
`Cargo.toml` at the phase base commit
`f95b9ef63e3e47fade0cdfae3e7b7d2d28a198be`, plus `sc-error`
([REQ-RUN-0708](requirements.md)). Optional dependencies are marked.

| Crate | Third-party list |
|---|---|
| `sc-storage` | `async-trait` (optional), `futures` (optional), `sc-error` |
| `sc-runtime-db-sqlite` | `hexide-testing` (optional), `async-trait` (optional), `futures` (optional), `tokio`, `rusqlite`, `tracing`, `sc-lint-attributes`, `sc-error` |
| `sc-runtime-db-sqlx` | `async-trait`, `futures-util`, `sqlx`, `sc-error` |
| `sc-invoke` | `async-trait`, `serde`, `serde_json`, `tokio`, `tokio-util`, `process-wrap`, `sc-error` |
| `monty-invoke` | `async-trait`, `monty`, `monty-types`, `serde_json`, `sha2`, `tokio`, `tokio-util`, `sc-error` |
| `sc-script` | `serde_json`, `tokio`, `tokio-util`, `pyo3` (optional), `sc-error`. Amended 2026-12-27 (phase-m pass 5): `thiserror` removed, because `sc-script` drops it |
| `sc-runtime-desktop` | `tauri`, `tokio`, `tokio-util`, `serde_json`, `sc-error` |
| `sc-ai` | `async-trait`, `futures`, `tokio-util`, `serde`, `serde_json`, `tokio`, `schemars`, `utoipa`, `reqwest` (optional), `sc-error` |

`sc-lint-attributes` counts as third-party only where it is the crates.io
package; in `sc-storage` and `sc-runtime-db-sqlx` at the base commit it
resolves to the workspace member `sc-record-attr`, so it is not in their lists.

The manifest format has no key for cargo features, so `sc-lint-boundary`
enforces only the inter-crate edges and the public facade list. The three
kinds of rule are enforced as follows:

| Rule | Enforced by |
|---|---|
| inter-crate edges and forbidden edges; public facade list | `sc-lint-boundary`, run by `just lint` |
| dependencies allowed only behind the `server` cargo feature (`axum` in `sc-transport`; `axum` and `rmcp` in `sc-command`) | the `cargo tree` criteria of [NFR-TRN-0007](sc-transport/requirements.md) (`server`-feature gating in `sc-transport`), [NFR-TRN-0008](sc-transport/requirements.md) (its tests with and without `server`), [NFR-CMD-0001](sc-command/requirements.md) and [NFR-RUN-0001](requirements.md) |
| `sc-runtime` wraps no `axum` or `rmcp` type ([NFR-RT-0001](sc-runtime/requirements.md)) | architecture review of the pull request |

Every published sc-runtime crate (ANC-006) also depends on the crates.io
package `sc-error` with the version requirement `>=0.2.3`
([REQ-RUN-0708](requirements.md)); it is part of each crate's third-party
list, not an edge of the table.

The edge `sc-runtime -> sc-config` is absent. `sc-runtime` does not depend on
`sc-config` and does not load configuration. `boundaries/sc-runtime/sc-runtime.toml`
lists `sc-runtime -> sc-config` under `forbidden_edges`.

**MUST statements:**

- The boundary manifests MUST encode exactly the edge table.
- For each crate, the manifest's `allowed_dependencies` MUST list exactly the union of the crates named in that crate's "Workspace crates it depends on" cell of the edge table with the third-party list of that crate's requirement above.

### Rationale

Two properties of the crate graph are the ones most likely to erode without
anyone noticing: there is no dependency edge among `sc-config`,
`sc-transport` and `sc-command`, and nothing server-side (`axum`, `rmcp`,
`sqlx`) is reachable from a CLI build. One convenient `use` breaks either, so
they are checked mechanically and not left to review: the first by
`sc-lint-boundary` on every lint run, the second by `cargo tree` criteria,
because the manifest format cannot express a cargo feature. Keeping the edge
table in one item stops the copies in the ADR and in the crate files from
drifting apart. The manifests also tell sprint planning which crates can be
built in parallel without touching each other.

### Success Criteria

1. Each manifest's `forbidden_edges` lists `"<owner> -> <target>"` strings
   only when `<target>` is a workspace member of that crate's lint tree at
   the sprint that creates the manifest (the inter-crate forbidden edges
   among the workspace library crates, added as each crate lands). Names that are
   crates.io packages (`sc-observability`, `sc-observability-otlp`,
   `sc-observability-types`, `tokio`, `sqlx`) and any edge-table target
   that is not a workspace member in that tree are not listed in
   `forbidden_edges` on sc-lint 0.8.0; criterion 2 enforces those names with
   `cargo tree`. The edge table states the full policy. No manifest of
   `sc-config`, `sc-transport` or `sc-command` lists another workspace crate
   under `allowed_dependencies`. `allowed_dependents` is `sc-config-py` only for
   `sc-config`; is empty for `sc-config-py`, `sc-runtime`,
   `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-cron` and `sc-script`;
   is `sc-script` for `monty-invoke`; is `sc-cron` and `monty-invoke` for
   `sc-invoke`; is `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-cron`
   for `sc-storage`; is `sc-runtime` and
   `sc-runtime-desktop` for `sc-transport`; and is `sc-runtime-desktop`,
   `sc-runtime`, `sc-cron` and `sc-script` for `sc-command`.
   `sc-observability-types` is a crates.io package, so it has no manifest
   and no `allowed_dependents` entry. The absent `sc-runtime` →
   `sc-config` edge is not copied into
   `allowed_dependents`. Sprint a-1 recorded this split in
   `docs/architecture.md`.
2. For each crate with a row in the edge table,
   `cargo tree -p <crate> -e normal --prefix none` prints no line beginning
   with `<name> ` (the name followed by a space) for any `<name>` in that
   crate's "Forbidden edges" cell. For `sc-transport` and `sc-command` the
   same holds with `--features server` added. Direct-depth trees for
   `sc-runtime` and `sc-cron` each contain `sc-observability-types ` and no
   `sc-observability ` or `sc-observability-otlp ` line. `sc-config` and
   `sc-transport` contain none of those three. Sprint b-13 records the
   types-only edge evidence.
3. The edge table, the crate dependency table of
   [ADR-RUN-0003](architecture.md) and the crate graph section of
   `docs/architecture.md` name the same workspace edges and the same
   forbidden edges.

## REQ-RUN-0101: Spike `examples/spike` proves the stack coexists

**Status:** Active  

### Requirement Statement

`examples/spike` in the `randlee/sc-runtime` repository is a throwaway proof,
built before any of the four library crates exists, so it uses the third-party
crates directly.

1. The spike MUST contain one server binary that, in a single process and on
   a single `axum` 0.8 `Router`, combines all of:
   - REST routes registered through `utoipa-axum` 0.2 `OpenApiRouter` with
     the `routes!` macro;
   - an `rmcp` 3.x `StreamableHttpService`, configured in stateless mode and
     mounted with `Router::nest_service("/mcp", service)`;
   - `sqlx` 0.9 with the `sqlite` feature, opening a SQLite database;
   - a Unix domain socket listener (`tokio::net::UnixListener`) passed to
     `axum::serve`.
2. The spike MUST contain exactly one async service function that reads or
   writes the SQLite database. The REST handler and the MCP tool MUST both
   call that function and MUST NOT contain SQL themselves.
3. The spike MUST contain a `clap` command-line client that connects to the
   server's socket using `reqwest` 0.13 `ClientBuilder::unix_socket(path)`
   and calls the REST route. It MUST NOT use `hyperlocal` or a custom
   connector.
4. Three clients MUST each reach that one service function against one
   running server process: `curl --unix-socket <path>` calling the REST
   route, the `clap` client, and an MCP client issuing `tools/call` on
   `/mcp`.

**OPEN:** what the spike's one operation does, its route path and its MCP
tool name are not stated; any single operation that touches SQLite satisfies
this requirement.

**OPEN:** which MCP client is used for the proof is not stated; any client
that speaks MCP Streamable HTTP over the Unix socket qualifies.

### Rationale

The whole architecture assumes that `axum`, `utoipa-axum`, `rmcp` and `sqlx`
share one router, one listener and one process, and that a CLI can reach that
listener over a Unix socket with stock `reqwest`. If any of that is false the
crate split and the template are wrong. Half a day of spike proves it before
four crates and a template are built on the assumption.

### Success Criteria

1. `cargo build` of `examples/spike` exits 0 with `axum`, `utoipa-axum`,
   `rmcp`, `sqlx` and `reqwest` in one dependency graph; the output of
   `cargo tree -i axum` for the spike package is recorded and shows exactly
   one `axum` version.
2. With the spike server running, `curl --unix-socket <socket> ...` on the
   REST route returns HTTP 200 and the operation's result.
3. With the same server process, the `clap` client returns the same
   operation's result and exits 0.
4. With the same server process, an MCP `tools/call` request to `/mcp`
   returns the same operation's result.
5. Inspect the spike source: one service function contains the only SQL; the
   REST handler and the MCP tool each call it.
6. The commands run for criteria 2 to 4 and their output are recorded in
   `docs/architecture.md` together with the evidence required by
   [REQ-RUN-0102](requirements.md).

---

## REQ-RUN-0102: Spike answers the four unverified facts and pins versions

**Status:** Active  

### Requirement Statement

The sc-runtime design relies on four facts it has not verified. The spike
sprint, named sprint a-1 (the work in `examples/spike` plus a scratch
`cargo-generate` template), MUST answer each one with recorded evidence, as
true, or as false together with what was found instead.

This table is the only definition of that evidence. ADR-RUN-0203 and
ADR-RUN-0402, both Active after sprint a-1, refer to its rows by id. Any
text beside a row id in those ADRs is a non-normative summary; the rows of
this item govern.

| Row | Fact to verify | Evidence required |
|---|---|---|
| V1 | `rmcp` 3.x, `utoipa-axum` 0.2 and `axum` 0.8 coexist on one `axum::Router` with no dependency version conflict. | `examples/spike` compiles with all three in one binary; `cargo tree -i axum` run on the spike package shows exactly one `axum` version; with the spike running, `curl --unix-socket`, the `clap` client and an MCP client each reach the one service function through that one router ([REQ-RUN-0101](requirements.md)). |
| V2 | `rmcp`'s `Parameters<T>` accepts a struct `T` that derives both `schemars::JsonSchema` and `utoipa::ToSchema`, with no clash between the two derives or their schemas. | The spike's request struct derives `Serialize`, `Deserialize`, `schemars::JsonSchema` and `utoipa::ToSchema`; it is used as an `axum` `Json<T>` body and as `Parameters<T>` in a `#[tool]`; it compiles and both calls answer; MCP `tools/list` returns an input schema for that tool, and `openapi.json` contains the same struct as a component schema. |
| V3a | The `cargo-generate` version pinned by sprint a-1 accepts, in `cargo-generate.toml`, placeholders of type `string`, `bool` and `array`, a conditional `ignore` list keyed on a placeholder value, and an `exclude` list; the exact syntax of each is known. | A scratch `cargo-generate.toml` using every one of these constructs, copied into the record, that the pinned version parses without error. |
| V3b | A conditional `ignore` list includes or excludes a whole file. | Two runs of the scratch template that differ only in one `bool` value: the conditionally ignored file is present in one output and absent in the other. |
| V4a | `cargo generate --path <template> --template-values-file <file> --name <n> --silent` runs with no prompt, including when a value is of type `array`. | The command line used; run with stdin closed it exits 0 and prints no prompt, and the rendered output contains the `string`, `bool` and `array` values from the values file. |
| V4b | A file listed under `exclude` (for example `AGENTS.md.j2`) is copied byte-for-byte without Liquid rendering. | A `.j2` file containing `{{ }}` expressions is byte-identical in the template and in the generated output (`cmp` exits 0). |

A fifth fact once listed for verification, how to dump MCP `tools/list` for
surface snapshots, MUST be recorded as closed without investigation, because
snapshot tooling is not part of this repository.

The spike sprint MUST also record the exact version used for each of `axum`,
`utoipa`, `utoipa-axum`, `rmcp`, `sqlx`, `reqwest` and `cargo-generate`.

All evidence and version pins MUST be written into `docs/architecture.md`.

ADR-RUN-0203 and ADR-RUN-0402 were the two `Proposed` ADRs, and each held
nothing but unverified facts. Sprint a-1 made both `Active`:

| ADR | Holds | Rests on rows |
|---|---|---|
| [ADR-RUN-0203](architecture.md) | that the pinned `rmcp`, `utoipa-axum` and `axum` versions coexist, and that one struct is both the `Parameters<T>` input and a `ToSchema` type; the version pins | V1, V2 |
| [ADR-RUN-0402](architecture.md) | the `cargo-generate` mechanics: conditional `ignore`, `exclude`, the non-interactive values file, the `cargo-generate.toml` syntax and the `cargo-generate` version pin | V3a, V3b, V4a, V4b |

Sprint a-1 moved both from `Proposed` to `Active`. Every row was true, so the
Decision text did not have to be replaced by a different mechanism. The
working cargo-generate syntax, including the array-`default` constraint, is
recorded in ADR-RUN-0402.

The shape decisions do not wait for the spike and are already `Active`:
[ADR-RUN-0202](architecture.md) (REST, OpenAPI and MCP on one `axum` router
and one listener) and [ADR-RUN-0401](architecture.md) (the generation
pipeline and the `answers.schema.json` contract). If V1 or V2 is false, the
pinned versions change, not the one-router shape.

Decided in this document: the sc-runtime design's Phase 0 exit gate "ADR
amendments written and accepted" is met by
[ADR-RUN-0001](architecture.md) (which amends SC scaffold ADR-013, the
single assembly point and command registry) and
[ADR-RUN-0201](architecture.md) (which carries SC scaffold ADR-014, the
daemon is always running) having Status `Active` in `docs/architecture.md`.
ADRs live in the architecture files; the design's `docs/adr/` directory is
not used.

### Rationale

These facts fix the dependency versions every crate uses and the template
syntax every template file uses. Planning later sprints around a guess would
turn each wrong guess into rework across four crates and the template, so
nothing may be planned around them as facts until the spike has answered
them.

### Success Criteria

1. `docs/architecture.md` contains, for each of the six rows V1, V2, V3a,
   V3b, V4a and V4b, the answer (true, or false with the finding) and the
   evidence named in that row.
2. `docs/architecture.md` records that the MCP `tools/list` dump question is
   closed as not needed.
3. `docs/architecture.md` lists an exact version (`major.minor.patch`) for
   each of `axum`, `utoipa`, `utoipa-axum`, `rmcp`, `sqlx`, `reqwest` and
   `cargo-generate`.
4. When the spike sprint closes, the `**Status:**` line of ADR-RUN-0203 and
   of ADR-RUN-0402 in `docs/architecture.md` reads `Active`, and
   `grep -n '^\*\*Status:\*\* Proposed' docs/architecture.md` prints
   nothing.
5. For each row answered false, the Decision text of the ADR that rests on
   it (ADR-RUN-0203 or ADR-RUN-0402, in the table above) has been changed to
   match the finding.
6. The `**Status:**` lines of ADR-RUN-0001 and ADR-RUN-0201 in
   `docs/architecture.md` read `Active`.
7. The evidence tables of ADR-RUN-0203 and ADR-RUN-0402 cite rows of this
   item by id (V1 to V4b); any text beside the id states nothing the row
   does not, and is marked as a non-normative summary.

---

## REQ-RUN-0103: `examples/spike` is rewritten once, then deleted

**Status:** Active  

### Requirement Statement

`examples/spike` in the `randlee/sc-runtime` repository is first written
directly on `axum`, `utoipa-axum`, `rmcp`, `sqlx` and `reqwest`, before the
four library crates exist.

1. Once `sc-config`, `sc-transport`, `sc-command` and `sc-runtime` exist, the
   spike MUST be rewritten to use them: its server is assembled with
   `sc_runtime::Daemon::builder()` and loads its configuration with
   `sc-config`, and its `clap` client connects with `sc_transport::Client`
   and parses responses as `sc_command::Envelope<T>`. The `Client` type and
   method names are illustrative until the contract sprint pins them
   ([REQ-TRN-0005](sc-transport/requirements.md)).
2. The rewritten spike's server `main.rs` MUST be under 30 lines; that
   measurement is [REQ-RUN-0204](requirements.md).
3. The directory `examples/spike` MUST be deleted before the `v0.1.0` tag is
   created. The tree at the `v0.1.0` tag MUST NOT contain it. This item owns
   the deletion rule; the release requirement refers to it.
4. After deletion, none of the root `Cargo.toml`, the root `justfile`, the
   files under `.github/workflows/` and the root `README.md` may refer to
   `examples/spike`. Files under `docs/` may still name it, because the
   spike evidence of [REQ-RUN-0102](requirements.md) is recorded there.

### Rationale

The spike is evidence that the stack works and that the crates make assembly
small; it is not a product. The template's widget example is the one example
projects are meant to copy. Leaving the spike in a release would give users a
second example that nobody maintains.

### Success Criteria

1. Before deletion, `examples/spike`'s `Cargo.toml` depends on `sc-runtime`,
   `sc-config`, `sc-transport` and `sc-command`, and its server source calls
   `Daemon::builder`.
2. `git ls-tree -r --name-only v0.1.0 | grep '^examples/spike/'` prints
   nothing.
3. At the `v0.1.0` tag, `grep -rn 'examples/spike' Cargo.toml justfile
   .github README.md` prints nothing.
4. At the `v0.1.0` tag, `cargo build --workspace` and `just test` exit 0,
   showing nothing depended on the spike.

---

## REQ-RUN-0202: CLI reports `DAEMON.NOT_RUNNING`; no database fallback

**Status:** Active  
**Version:** 3.2.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003, ANC-010; ruling pyr
R1): the CLI passes the transport error on as `sc_error::Error` through `?`,
with no mapping to `OpError`; the generated CLI adds the hint
`run <app> daemon start` to a `DAEMON.NOT_RUNNING` error, and `sc-error-cli`
renders it and chooses the exit code ([REQ-RUN-0709](requirements.md)). The
former kind, message and `suggested_action` table is removed. Split
2026-12-27 (ruling pyr, phase-m) into one concern per record: the no-database
rule moved to [REQ-RUN-0710](requirements.md), the no-auto-start rule to
[REQ-RUN-0711](requirements.md), and the other transport failures to
[REQ-RUN-0712](requirements.md).

Amended 2026-12-27 (phase-m, architect decisions D29 and D39): a failure
while running a chosen operation, including a transport failure such as
`DAEMON.NOT_RUNNING`, is an operation failure, and under `--json` it is an
envelope on stdout. Only an argument error, or an error before an operation
is chosen, is written by `sc-error-cli` to stderr as the bare sc-error/1
document, with no envelope ([REQ-SEC-0003](sc-error-cli/requirements.md)).

This applies to the `cli` crate of a project generated from `template/`.
`<app>` below is the project's application name. The daemon cannot be reached
when the socket file does not exist or the connection is refused; the
`sc-transport` client then returns `TransportError::DaemonNotRunning`
([REQ-TRN-0006](sc-transport/requirements.md)). Whether `connect` or the first
`get` or `post` call returns it is open in
[REQ-TRN-0005](sc-transport/requirements.md). Every `TransportError` keeps the
code, class and message that `sc-transport` declares for it
([ADR-TRN-0001](sc-transport/architecture.md)). The envelope is
`{version, ok, data, error}`. Open question: the format and stream of the
message when `--json` is not given are not stated.

**MUST statements:**

- When the daemon cannot be reached, the CLI MUST report an `sc_error::Error` with the code `DAEMON.NOT_RUNNING` whose hints include `run <app> daemon start`, with `<app>` replaced by the application name.
- When the daemon cannot be reached, the CLI MUST exit with a non-zero status.
- When the daemon cannot be reached and the command was given `--json`, the CLI MUST print to stdout one envelope with `ok` equal to `false`, `data` equal to `null`, and `error` equal to the sc-error/1 document of that error.

### Rationale

The daemon is the only process allowed to open the local database, and it
holds an exclusive lock on `<instance-root>/daemon.lock` to stay the only
one. `<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)). A CLI that fell
back to opening the database itself would be a second
writer to a SQLite file and a second code path to SQL, and would behave
differently depending on whether a daemon happened to be up. Every CLI
command therefore needs a running daemon. In Phase A the absence of a daemon
gets a typed code an agent can branch on and a hint that says how
to fix it. Deferred REQ-RUN-0206 may later add an optional auto-start layer
without changing the transport or envelope contracts.

### Success Criteria

A host-safe in-process test may exercise the CLI command path without
spawning the binary.

1. A host-safe test gives the generated CLI command path
   `TransportError::DaemonNotRunning` with `--json` selected. It asserts:
   the exit status is non-zero; the output parses as JSON; `ok` is `false`;
   `data` is `null`; `error.code` is `"DAEMON.NOT_RUNNING"`;
   `error.hints` contains `"run <app> daemon start"` with the
   application name substituted.
2. On an isolated machine ([NFR-RUN-0010](requirements.md)), a test runs the
   real CLI binary with `--json` against an endpoint where no daemon is
   listening and asserts the same envelope as criterion 1 and a non-zero exit
   status.

---

## REQ-RUN-0710: The generated CLI reaches data only through the daemon

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand Lee

### Requirement Statement

Split 2026-12-27 from [REQ-RUN-0202](requirements.md) (ruling pyr, phase-m). This applies to the `cli` crate of a project generated from `template/`. The rule that a CLI links no daemon-side dependency is owned by [NFR-RUN-0001](requirements.md).

**MUST statements:**

- The CLI MUST reach data only by sending HTTP requests to the daemon through `sc_transport::Client`.

**MUST NOT statements:**

- The CLI MUST NOT open the database.
- The `cli` crate MUST NOT have `sqlx` or any generated `store-*` or `service` crate among its normal (non-dev) dependencies.

### Rationale

The daemon is the only process allowed to open the local database. A CLI that fell back to opening the database itself would be a second writer to a SQLite file and a second code path to SQL.

### Success Criteria

1. `cargo tree -p <project>-cli -e normal --prefix none` in the generated project prints no line beginning with `sqlx `, `<project>-service `, or a store package (the name followed by a space).
2. The isolated-machine run of [REQ-RUN-0202](requirements.md) criterion 2 finds no database file in the instance root afterwards.

---

## REQ-RUN-0711: Report-only CLI commands do not start the daemon

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand Lee

### Requirement Statement

Split 2026-12-27 from [REQ-RUN-0202](requirements.md) (ruling pyr, phase-m). This applies to the `cli` crate of a project generated from `template/`. The generated CLI provides an explicit `daemon start` subcommand that execs the daemon binary named `{app}-daemon` beside the CLI binary; that subcommand is not auto-start. A later optional auto-start layer may amend launch behavior under deferred [REQ-RUN-0206](requirements.md).

**MUST NOT statements:**

- A report-only command MUST NOT start the daemon.
- The reusable transport client MUST NOT spawn a daemon.
- The reusable transport client MUST NOT retry a request to wait for daemon readiness.

### Rationale

A command that silently started a daemon would behave differently depending on whether a daemon happened to be up; the absence of a daemon is reported with a typed code instead ([REQ-RUN-0202](requirements.md)).

### Success Criteria

1. The isolated-machine run of [REQ-RUN-0202](requirements.md) criterion 2 finds no `daemon.lock` and no `daemon.sock` in the instance root afterwards.

---

## REQ-RUN-0712: Other CLI transport failures are not `DAEMON.NOT_RUNNING`

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand Lee

### Requirement Statement

Split 2026-12-27 from [REQ-RUN-0202](requirements.md) (ruling pyr, phase-m). This applies to the `cli` crate of a project generated from `template/`. How the `sc-transport` client presents a non-2xx response is open in [REQ-TRN-0006](sc-transport/requirements.md).

**MUST NOT statements:**

- The CLI MUST NOT report a timeout or an undecodable response body as `DAEMON.NOT_RUNNING`.
- The CLI MUST NOT report a response that arrives with a non-2xx HTTP status as `DAEMON.NOT_RUNNING`.

### Rationale

A response, or a timeout after connecting, proves a daemon is running, so reporting it as not running would send a person or an agent to start a second daemon.

### Success Criteria

1. A host-safe test gives the CLI reporting path a transport failure that is not `DaemonNotRunning` (an undecodable response body) and asserts that `error.code` is not `"DAEMON.NOT_RUNNING"`.

---

## REQ-RUN-0204: Rewritten spike `main.rs` is under 30 lines

**Status:** Active  

### Requirement Statement

`examples/spike` is first written directly on `axum`, `utoipa-axum`, `rmcp`
and `sqlx`, then rewritten on the four library crates `sc-config`,
`sc-transport`, `sc-command` and `sc-runtime`.

1. After the rewrite, the `main.rs` of the spike's server binary MUST be
   under 30 lines, that is 29 lines or fewer.
2. Lines are counted with `wc -l`: every physical line counts, including
   blank lines, comments, `use` lines and attributes. This counting rule is
   decided in this document.
3. That `main.rs` MUST itself contain the whole start-up sequence: loading
   configuration with `sc-config`, the call chain
   `sc_runtime::Daemon::builder(...)` with `.stores(...)`, `.routes(...)`,
   `.mcp(...)` and `.run().await`, and turning the result into the process
   exit code. It MUST NOT meet the limit by moving that sequence into another
   file.
4. The router function, the MCP service, the `Stores` struct and the service
   function MAY live in other files of the spike; they are project wiring,
   not assembly.

The spike server `main.rs` is `examples/spike/server/src/main.rs`. The client
binary is `examples/spike/cli`. `examples/spike` is its own Cargo package,
excluded from the root workspace.

### Rationale

The product's first principle is that the framework instantiates the parts
and the project only wires them. This requirement is the measurable form of
that claim: if assembling a daemon with lock, stores, router, OpenAPI, MCP,
listener and graceful shutdown still takes a page of code, the crates have
not removed the hand-assembly they exist to remove.

### Success Criteria

1. `wc -l` on the rewritten spike server's `main.rs` prints a number less
   than 30.
2. Inspect that `main.rs`: it contains the `sc-config` load call,
   `Daemon::builder`, `.stores(`, `.routes(`, `.mcp(`, `.run()` and the exit
   code mapping.
3. The rewritten spike still passes the three-client check of
   [REQ-RUN-0101](requirements.md): `curl --unix-socket`, the `clap` client
   and an MCP client each reach the one service function.

---

## REQ-RUN-0205: One listener serves routes, OpenAPI, health and `/mcp`

**Status:** Active  

### Requirement Statement

A daemon assembled with `sc_runtime::Daemon::builder()` MUST serve all of the
following from one `axum::Router`, served unchanged on every listener `run()`
binds (a Unix domain socket, or a TCP address and port), in one process. This
item states the end-to-end property; what the `sc-runtime` crate merges and
mounts to achieve it is [REQ-RT-0004](sc-runtime/requirements.md).

| What | Source |
|---|---|
| The project's own routes (in the template: `POST /ops/widget.create` and `POST /ops/widget.get`) | the `utoipa_axum::OpenApiRouter` returned by the project's `.routes(...)` closure |
| The OpenAPI document `openapi.json` describing those routes | generated from the same `OpenApiRouter`; the project writes no separate spec |
| A health route | added by `sc-runtime` |
| The MCP endpoint at path `/mcp` | the `rmcp` `StreamableHttpService` returned by the project's `.mcp(...)` closure, mounted with `nest_service("/mcp", ...)` |

1. MCP MUST NOT run in a separate process, binary or port.
2. When the project gives no `.mcp(...)` closure, `/mcp` MUST NOT be served,
   and the other three MUST still be served.
3. v0.1 binds exactly one listener. `TransportConfig` is `#[non_exhaustive]`
   and has no `additional_endpoints` field. `sc-transport` can bind either a
   Unix domain socket or a TCP address ([REQ-TRN-0003](sc-transport/requirements.md));
   `Daemon::builder()` serves the one endpoint that resolver returns. A later
   release may add a second listener without changing that v0.1 field list.

The OpenAPI document is `GET /openapi.json`. The health route is `GET /health`,
status 200, and the body is the `sc_command` success envelope from
`sc_command::Envelope`'s server-feature Axum `IntoResponse`, with data
`{ "status": "ok" }`.

### Rationale

A project's CLI, its browser frontend and its MCP clients all talk to the
same daemon; one listener means one endpoint to configure, one thing to
secure and one process to supervise. Serving `openapi.json` from the daemon
lets a frontend generate its own TypeScript client with whichever generator
it prefers, without this project choosing one.

### Success Criteria

1. A test starts a daemon with `sc_runtime::testing::DaemonFixture`, with an
   MCP closure. The fixture exposes its resolved endpoint
   ([REQ-RT-0006](sc-runtime/requirements.md)), which the test needs because
   the MCP request is Streamable HTTP and cannot be sent with the JSON
   `get`/`post` client of `sc-transport`. Through that single endpoint the
   test: posts to
   `/ops/widget.create` and gets an envelope back; fetches `openapi.json` and
   asserts it parses as JSON, has an `openapi` field, and its `paths` contain
   `/ops/widget.create`; requests the health route and gets a success
   status; sends an MCP `tools/list` request to `/mcp` and gets a result
   listing `widget_create`.
2. A test starts a daemon without an MCP closure and asserts a request to
   `/mcp` returns HTTP 404 while the other three still answer.
3. Inspect the generated `crates/daemon`: it starts one process and no code
   in it binds a second listener for MCP.

---

## REQ-RUN-0206: CLI auto-starts the daemon with a clean, launchd-equivalent launch

**Status:** Deferred — post-core application layer

**Disposition (2026-09-21):** The owner-directed Phase A recut returns to the
original five-milestone core plan. Auto-start is not required to prove or
publish the reusable crates or the minimal JSON-driven template. The detailed
design below is preserved as decision history and as input to a later optional
application layer, but it is not binding on Phase A and no Phase A criterion
may claim it complete. Its future design must be evaluated against generated
applications after the core release.

### Requirement Statement

Decided by the owner on 2026-09-20. The sc-runtime design document records
report-only as the default and leaves auto-start undecided; this item
replaces that default.

This applies to the production code of the `cli` crate of a project
generated from `template/`: it describes how a real user's or agent's
command starts the real daemon. How tests may start daemons is a separate
rule ([NFR-RUN-0010](requirements.md)).
`<app>` is the project's application name. `<instance-root>` is the
per-application, per-user directory resolved by sc-transport, or an
explicitly supplied path; its default location is undecided
([REQ-TRN-0002](sc-transport/requirements.md)).

1. Auto-start MUST be the default. When a CLI command finds that the daemon
   is not running (the `sc-transport` client returns
   `TransportError::DaemonNotRunning`,
   [REQ-TRN-0006](sc-transport/requirements.md)), the CLI MUST start the
   daemon, wait until the daemon accepts a connection on the resolved
   endpoint, and then run the command the user asked for.
2. The daemon the CLI starts MUST be started the same way it starts when
   launchd (the macOS service manager) launches it cleanly from its service
   definition. The started process MUST be the same program, and its
   environment, working directory, standard input, output and error, and
   session MUST be the ones a launchd launch gives it, not the ones the CLI
   process has. Its arguments MUST be the service definition's arguments,
   plus only the explicit values obligation 4 adds. That exception is
   decided in this document: the owner decided the clean, launchd-equivalent
   launch and that the environment must not leak; the alternative that needs
   no exception is recorded in the first OPEN below.
   The daemon's startup directory (its working directory when it starts)
   MUST always be the same directory, whoever starts it and from wherever:
   the same for a launchd start and a CLI start, and the same whatever
   directory the CLI was run from (decided by the owner on 2026-09-20). It
   MUST NOT be the CLI's current directory.
3. The daemon MUST NOT inherit the environment of the CLI process. No
   environment variable set in the shell, agent session or parent process
   that ran the CLI may appear in the daemon's environment because the CLI
   started it. This is the known failure mode of auto-start: variables
   leaking from whichever caller happened to start the daemon make the
   daemon behave differently from one start to the next, and the leak
   persists for the life of the daemon.
4. Every value the daemon needs from the CLI's invocation MUST be passed
   explicitly and visibly, never through inherited environment. In
   particular, an endpoint or instance root that the CLI resolved from
   `--endpoint` or from `SC_ENDPOINT` in its own environment
   ([REQ-RUN-0310](requirements.md)) MUST reach the daemon as an explicit
   argument or configuration value; otherwise the daemon, which does not see
   the CLI's `SC_ENDPOINT`, would bind somewhere else and the CLI would never
   reach it.
5. The daemon MUST outlive the CLI command that started it, and MUST NOT be
   stopped by the CLI process exiting or by its terminal closing.
6. Two CLI commands that auto-start at the same time MUST end with exactly
   one daemon. The `daemon.lock` singleton
   ([REQ-RT-0002](sc-runtime/requirements.md)) decides the winner; the CLI
   whose daemon lost MUST NOT treat that as a failure and MUST connect to
   the daemon that won. If the daemon that won is not reachable at the
   endpoint this CLI resolved (for example it was started on the default
   socket while this CLI was given another endpoint), obligation 7 applies.
7. When auto-start is disabled, or when the daemon the CLI started does not
   become reachable, the CLI MUST report `DAEMON.NOT_RUNNING` exactly as
   [REQ-RUN-0202](requirements.md) states, and MUST NOT retry without bound.
8. The CLI MUST still have no direct-database mode
   ([REQ-RUN-0202](requirements.md)); starting the daemon is the only thing
   it does about a missing daemon.
9. Auto-start starts a real daemon process, so the tests of this item MUST
   run only on an isolated machine, a virtual machine or an ephemeral CI
   runner, and never on a developer's host
   ([NFR-RUN-0010](requirements.md)). On that machine they MAY use the
   default `<instance-root>`; tests that share one `<instance-root>` MUST NOT
   run at the same time.

**OPEN:** which directory the fixed startup directory is (for example
`<instance-root>`, or a directory the service definition names) is not
decided. It matters beyond auto-start: `sc_config::load` reads the `config`
directory relative to the current working directory
([REQ-CFG-0031](sc-config/requirements.md)), so the startup directory decides
which configuration files the daemon reads unless the daemon is given the
config directory explicitly.

**OPEN:** what auto-start does when the CLI's resolved endpoint or instance
root is not the default (an `--endpoint` value, `SC_ENDPOINT`, or an explicit
instance root is in effect) is not decided. Either the daemon is started with
those values passed explicitly, which is the exception in obligation 2; or
auto-start applies only to the default endpoint and the CLI reports
`DAEMON.NOT_RUNNING` whenever an override is in effect, which keeps the launch
exactly equal to the launchd launch but leaves obligation 9's tests needing
another way to reach a tempdir.  
**OPEN:** the carrier by which the CLI passes a resolved endpoint and
instance root to the daemon it starts is not decided: command-line arguments
of the daemon (the `--endpoint` option of
[REQ-RUN-0310](requirements.md); whether the binaries accept an
instance-root option is OPEN there), or a configuration value and where it is
stored.  
**OPEN:** the mechanism that satisfies obligation 2 is not decided: asking
launchd to start the daemon's registered job (so launchd itself performs the
launch), or spawning the daemon directly with an environment, working
directory, standard streams and session constructed to match a launchd
launch. A job started from its registered definition takes no
per-invocation values, so the first mechanism cannot satisfy obligation 4 or
obligation 9 on its own; if it is chosen, the decision MUST also say how a
non-default endpoint or instance root is handled.  
**OPEN:** the equivalent on Linux (for example a systemd user unit) and on
Windows is not decided; obligations 3 to 9 apply on every platform.  
**OPEN:** whether the generated project ships a launchd service definition
(and the Linux and Windows equivalents), where it is installed, and what
program path, arguments, environment and working directory it names, are not
decided. Obligation 2 needs that definition to exist, because it is what
"the same way" is measured against; until it and the mechanism are decided,
the equality clause of obligation 2 cannot be checked, and the binding floor
on every platform is obligation 3 together with: the daemon does not inherit
the CLI's working directory, terminal, standard streams or session. A
shipped definition is a rendered file, so it also changes the layout owned by
[REQ-RUN-0301](requirements.md).  
**OPEN:** how auto-start is disabled (a command-line option, a configuration
value, an environment variable, or more than one) is not decided.  
**OPEN:** how long the CLI waits for the started daemon to accept a
connection, and how it polls, are not decided.  
**OPEN:** which crate holds the auto-start code is not decided. Each option
has a cost. The generated `cli` crate conflicts with nothing, but the code is
then copied into every project and cannot be upgraded
([ADR-RUN-0002](architecture.md)). `sc-transport` requires narrowing the
crate-wide ban on process spawning in
[REQ-TRN-0006](sc-transport/requirements.md) (its criterion on
`std::process::Command` and `tokio::process`) to the `Client` code, and
amending [NFR-TRN-0001](sc-transport/requirements.md) if a dependency is
added. A new library crate requires amending
[REQ-RUN-0001](requirements.md),
[REQ-RUN-0005](requirements.md), [ADR-RUN-0002](architecture.md) and
[ADR-RUN-0003](architecture.md), and the crate must itself satisfy
[NFR-RUN-0001](requirements.md).  
**OPEN:** whether the generated CLI also provides explicit `daemon start`
and `daemon stop` subcommands is not decided
([REQ-RUN-0202](requirements.md)).

### Rationale

Every CLI command needs a running daemon, so a person or an agent who types a
command should get its result, not an instruction to start something first.
Auto-start is only safe if the daemon it produces is the same daemon every
time. A daemon that inherits the environment of whoever ran the first
command carries that caller's variables (credentials, proxy settings, tool
overrides, an agent session's variables) for as long as it lives, behaves
differently depending on who started it, and cannot be reproduced when it
misbehaves. Requiring the launch to be the one launchd performs gives one
definition of a clean start, used both at login and on demand, and makes the
CLI-started daemon indistinguishable from the service-started one.

### Success Criteria

Every criterion below starts a real daemon process, so all of them run only
on an isolated machine ([NFR-RUN-0010](requirements.md)), never on a
developer's host. Where a criterion says "a fresh tempdir instance root", the
test on that machine MAY use the default `<instance-root>` instead, emptied
before the test, when the binaries have no way to be given an explicit one
(that is OPEN in [REQ-RUN-0310](requirements.md)). Criterion 3 is
conditional on the non-default-endpoint OPEN and the carrier OPEN of this
item.

1. A test runs a generated CLI command with a fresh tempdir instance root
   and no daemon running. It asserts: the command succeeds and returns the
   operation's result; afterwards a daemon holds `daemon.lock` in that
   tempdir; a second command succeeds without starting another daemon.
2. The same test runs the first command with a sentinel environment variable
   set in the CLI's environment only (a name no service definition sets). It
   reads the started daemon's environment from outside the process (the
   operating system's process-inspection facility) and asserts the sentinel
   is absent.
3. A test sets `SC_ENDPOINT` in the CLI's environment only, to a socket path
   in the tempdir, and runs a command with no daemon running. It asserts the
   command succeeds, which shows the endpoint reached the daemon explicitly
   (obligation 4), and that the daemon's environment does not contain
   `SC_ENDPOINT`.
4. A test runs two CLI commands at the same moment against one fresh tempdir
   instance root with no daemon running. Both succeed, and exactly one
   daemon process holds `daemon.lock` afterwards.
5. A test runs a CLI command from one directory, stops the daemon, and runs
   a CLI command from a different directory; each time it reads the started
   daemon's working directory from outside the process and asserts it is the
   same directory and is neither of the two directories the CLI was run
   from.
6. A test starts the daemon through a CLI command run under a
   pseudo-terminal, waits for the CLI process to exit, closes the terminal,
   and asserts the daemon still answers a request. It also asserts the
   daemon's standard input is not that terminal and its session id differs
   from the CLI's.
7. A test runs a command with auto-start disabled and no daemon running, and
   asserts the `DAEMON.NOT_RUNNING` result of
   [REQ-RUN-0202](requirements.md) and that no daemon was started (the
   tempdir instance root contains no `daemon.lock` and no `daemon.sock`).
   This criterion is conditional on the OPEN above on how auto-start is
   disabled.
8. A test makes the started daemon fail to become reachable (for example the
   instance root is a regular file) and runs the command with `--json`. It
   asserts that within the bounded wait the CLI exits non-zero and prints the
   envelope of [REQ-RUN-0202](requirements.md): `ok` is `false`, `data` is
   `null`, `error.code` is `"DAEMON.NOT_RUNNING"` and
   `error.suggested_action` is `"run <app> daemon start"` with the
   application name substituted.
9. Once the mechanism and service-definition OPENs are decided: on macOS, a
   test compares a CLI-started daemon with the same daemon started by launchd
   from its service definition, and asserts that the environment, working
   directory and standard streams are equal, that each daemon is the leader
   of its own session with no controlling terminal, and that the arguments
   are equal apart from the explicit values of obligation 4.

---

## REQ-RUN-0304: Fewer than ten Liquid conditional lines in template Rust

**Status:** Active  
**Version:** 1.3.0
**Last Updated:** 2026-12-31

### Requirement Statement

`cargo-generate` renders files under `template/` with the Liquid template
language. Liquid control tags are written `{% ... %}` (for example
`{% if mcp %}` and `{% endif %}`); value substitutions are written
`{{ ... }}`. Value substitutions, such as the project name, are not
conditional lines and are not limited by this requirement. The counting rule
for conditional lines is decided in this document.

The permitted Liquid locations are exactly these eight:

- around fields of the project's `Stores` struct in the `service` crate
  (they depend on option `db`);
- around the `pub mod mcp;` line of `crates/daemon/src/lib.rs` (it depends
  on option `mcp`, because `mcp.rs` is omitted when `mcp` is `false`);
- around the `.mcp(...)` line of the `Daemon::builder()` chain in
  `crates/daemon/src/main.rs` (it depends on option `mcp`);
- around the `pub mod view;` line of `crates/daemon/src/lib.rs` (it depends
  on option `mcp_app`; shipped in phase-j);
- around the `pub mod scripts;` line of `crates/daemon/src/lib.rs` and its
  registration call (they depend on option `script_endpoints`).
  Added 2026-12-23 in phase-l (architect ruling R12);
- around the `pub mod ai;` line of `crates/daemon/src/lib.rs` and its single
  composition call (they depend on option `ai`).
  Added 2026-12-31 in phase-n (D50);
- around the CLI's `mod ai;` line in `crates/cli/src/lib.rs` and its single
  dispatch line (they depend on option `ai`).
  Added 2026-12-31 in phase-n (D50);
- around the `pub mod ai;` line of `crates/api-types/src/lib.rs` (it depends
  on option `ai`, because `ai.rs` there is dropped by the conditional
  `ignore` list when `ai` is `false`).
  Added 2026-12-31 in phase-n (D50.2).

Every other piece of AI code lives in whole files that `cargo-generate`'s
conditional `ignore` list drops when `ai` is `false`.

The `ignore` mechanism is conditional on [ADR-RUN-0402](architecture.md),
which sprint a-1 made Active.

**MUST statements:**

- Across all `.rs` files under `template/`, the number of conditional lines MUST be fewer than ten.
- Every Liquid control tag in a `.rs` file under `template/` MUST stand at one of the permitted Liquid locations.
- Every other difference between generated variants MUST be made by including or excluding a whole file through a conditional `ignore` list in `template/cargo-generate.toml`.

**MUST NOT statements:**

- A Liquid control tag MUST NOT vary the body of a function, a handler, a query or a test in a `.rs` file under `template/`.

### Rationale

Rust source threaded with template conditionals cannot be compiled, formatted,
linted or read as Rust while it sits in `template/`, and every conditional
creates a variant that no test may be exercising. Whole-file inclusion keeps
each template `.rs` file valid Rust and makes the set of variants equal to
the set of fixtures CI already generates and tests.

Amended 2026-12-23 in phase-l (architect ruling R12): the script endpoint
registration lives in whole files that `script_endpoints` includes or excludes
through the conditional `ignore` list; the one new permitted Liquid location is
the `pub mod scripts;` line of the daemon's `lib.rs` and its registration
call. The `pub mod mcp;` location now names `lib.rs`, where the shipped
template has it (`template/crates/daemon/src/lib.rs:6`), and the existing
`pub mod view;` line (`lib.rs:21`, phase-j) is listed. The record was also brought to the record format: the four numbered
obligations became MUST and MUST NOT statements with unchanged meaning.

Amended 2026-12-31 in phase-n (decision D50): the `ai` option adds two
permitted Liquid locations, the daemon's `pub mod ai;` line with its single
composition call and the CLI's `mod ai;` line with its single dispatch line.
The fewer-than-ten limit and every obligation are unchanged.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` (or a `just lint` step) scans `template/**/*.rs`, counts conditional lines, and fails when the total is ten or more.
- [ ] For every match of `grep -rn '{%' template --include='*.rs'`, the tag pair encloses only one of: fields of the `Stores` struct, the line `pub mod mcp;`, the `.mcp(...)` line, the line `pub mod view;`, or the line `pub mod scripts;` and its registration call. Any other match fails this criterion.
- [ ] Every file that exists in one generated variant and not in another is named in a conditional `ignore` list in `template/cargo-generate.toml`.

## REQ-RUN-0305: `AGENTS.md` and `CLAUDE.md` are rendered by `sc-compose`

**Status:** Active  

### Requirement Statement

1. The template MUST contain `template/AGENTS.md.j2` and
   `template/CLAUDE.md.j2`. Both MUST be Jinja templates with frontmatter, in
   the form the `sc-compose` tool validates and renders, matching the
   agent-document templates of the sc-ai-cli project.
2. Both files MUST be listed under `exclude` in
   `template/cargo-generate.toml`. `exclude` makes `cargo-generate` copy a
   file into the generated project byte-for-byte without Liquid rendering.
   That behaviour is recorded in [ADR-RUN-0402](architecture.md), which
   sprint a-1 made Active.
3. After `cargo generate` finishes, the generation driver
   `scripts/new_project.py` MUST run `sc-compose` on the two copied `.j2`
   files, giving it the same answers JSON that drove `cargo generate`, to
   produce `AGENTS.md` and `CLAUDE.md` at the root of the generated project.
4. The driver MUST then delete `AGENTS.md.j2` and `CLAUDE.md.j2` from the
   generated project.
5. If `sc-compose` fails, the driver MUST fail the run and name the
   `sc-compose` step. This failure behaviour is decided in this document.
6. This item owns the `sc-compose` step and the removal of the `.j2` files;
   the driver pipeline requirement refers to it.
7. These two files MUST NOT contain Liquid syntax intended for
   `cargo-generate`.

**OPEN:** the exact `sc-compose` command line (how the answers JSON and the
input and output paths are passed) is not stated.

**OPEN:** the frontmatter keys these two files must carry are not stated;
they follow whatever `sc-compose` validates.

### Rationale

Liquid (used by `cargo-generate`) and Jinja (used by `sc-compose`) both write
substitutions as `{{ }}`, so one engine cannot safely process a file written
for the other. The agent documents stay validated Jinja because that is what
the sc-ai-cli templates and the `p3-nuget-template` pipeline already use;
each tool does the job it is built for and no render engine is written here.

### Success Criteria

1. `template/cargo-generate.toml` lists `AGENTS.md.j2` and `CLAUDE.md.j2`
   under `exclude`.
2. After `just new <dest> --var-file wizard/fixtures/sqlite-mcp.json`,
   `<dest>/AGENTS.md` and `<dest>/CLAUDE.md` exist and are non-empty.
3. In the same `<dest>`, `find . -name '*.j2'` prints nothing.
4. In the same `<dest>`, `grep -n '{{\|{%' AGENTS.md CLAUDE.md` prints
   nothing, showing no unrendered template syntax remains.
5. A driver test with a stub `sc-compose` that exits 1 asserts the driver
   exits non-zero and its error output names `sc-compose`.

---

## REQ-RUN-0306: Plain `cargo generate` works without wizard or driver

**Status:** Active  

### Requirement Statement

The normal way to generate a project is `just new <dest>`, which runs the
driver `scripts/new_project.py` and, by default, the Wyvern wizard. This
requirement covers a person who has neither.

1. This command MUST generate a project, with `cargo-generate` prompting in
   the terminal for each option:

   ```text
   cargo generate --git https://github.com/randlee/sc-runtime template --name <project>
   ```

   The second positional argument `template` tells `cargo-generate` to use
   the `template/` subfolder of the repository as the template root.
2. It MUST NOT require Wyvern, `sc-compose`, Python, or any file under
   `wizard/` or `scripts/`.
3. Every placeholder in `template/cargo-generate.toml` MUST therefore carry
   its own `prompt` text and, where the option has a default, its own
   `default`, identical to the default in `wizard/answers.schema.json`.
4. The template tree MUST be the same one the driver uses. There MUST NOT be
   a second template, a branch, or files that exist only for this path.
5. Accepting every default MUST produce a project in which
   `cargo build --workspace` exits 0. That this is the meaning of "works" is
   decided in this document.

**OPEN:** in this path nothing runs `sc-compose`, so the generated project
keeps `AGENTS.md.j2` and `CLAUDE.md.j2` unrendered and has no `AGENTS.md` or
`CLAUDE.md`. Whether that is accepted, or documented with a manual
`sc-compose` step, is not decided.

**OPEN:** the default values of the options are not decided, so which variant
"every default" produces is not decided.

A CI job accepts every default with no prompt by running
`cargo generate --path template --template-values-file <file> --name <project> --silent`
with stdin closed. Sprint a-1 proved that command, including an array value,
on cargo-generate 0.25.1. The syntax and pin are in Active
[ADR-RUN-0402](architecture.md). The destination directory must already exist.

### Rationale

The wizard and the driver are conveniences layered on a standard
`cargo-generate` template. Someone without Wyvern or Python must not be locked
out, and keeping one template tree for both paths means the path most people
use and the path CI tests cannot drift apart.

### Success Criteria

1. A CI job runs `cargo generate --path template --name plain-defaults` with
   every placeholder left at its default and no prompt answered by hand; it
   exits 0. The job has no Wyvern, no `sc-compose` and does not call
   `scripts/new_project.py`. This job is the one recorded exception to the
   rule that CI calls `cargo` only through `just` recipes
   ([REQ-RUN-0004](requirements.md)). Once the no-prompt mechanism above is
   decided: the job uses it.
2. In the project that job produced, `cargo build --workspace` exits 0.
3. Every placeholder in `template/cargo-generate.toml` has a `prompt` key; a
   unit test asserts each placeholder default equals the schema default for
   the same key.
4. The repository contains exactly one `cargo-generate.toml`.
5. A recorded manual check, made once before the `v0.1.0` tag and again when
   `template/cargo-generate.toml` changes: the `--git` command of obligation
   1, run against the pushed repository, prompts for each option and renders
   a project in which `cargo build --workspace` exits 0. The command, date
   and result are recorded in the release pull request.

---

## REQ-RUN-0307: sc-lint consumer install

**Status:** Active  
**Version:** 0.4.0
**Last Updated:** 2026-12-23

### Requirement Statement

Every SC repository exposes the same base `just` commands. sc-lint installs
them. The minimum sc-lint version is `0.8.9`, for this repository and for a
generated project. This item is the only record that states that number;
other records refer to it. The placeholder `Justfile` and the prototype-handoff order are
retired.

1. The install command is `sc-lint init --just`.
2. The template commits `template/sc-lint.toml`, whose `minimum_version` is
   the minimum version above, and `template/.sc-lint/bootstrap.py`. The root
   `sc-lint.toml` carries the same `minimum_version` (statement below).
   `sc-lint.toml` is the consumer pin.
   The only additional invocation wiring is the three analyzer entries below
   and the generated project's own consumer-owned verification entries:
   the lint entries `fmt`, `clippy` and `view-build` and the test entries `workspace`, `schema-stale`, `ui-unit`, `ui-types`, `parity` and `scripts` (decision run-phase-j.269; `scripts` amended 2026-12-23 in phase-l: it runs the generated project's pytest suite of its script endpoints).
3. The public recipes are `setup`, `lint`, `test`, and `upgrade`, except the
   generated project's own `api_snapshots` test, `api_bless` example and
   `api-bless`/`api-check` recipes (phase-j intent A5; decisions
   run-phase-j.177 and run-phase-j.247).
4. Amended 2026-12-07: removed with offline query data. Phase-h stores
   have no offline query data and no `db-prepare` step
   ([ADR-RUN-0301](architecture.md), point 1).
5. The recipe names `lint` and `test` are the standard SC base command names
   (statement below). `setup` and `upgrade` are part of the same
   public set.
6. Rendered `.github/workflows/ci.yml` runs lint and tests through `just`
   (statement below). `AGENTS.md` and `CLAUDE.md` refer to those
   commands by name only.
7. Tests that start the daemon as a separate process never execute on a
   developer's host ([NFR-RUN-0010](requirements.md)). Whether `just test`
   also runs them inside an isolated machine is the question recorded there.
8. a-6 owns the generated consumer install. This item owns the recipe names
   and the files the template commits. The rule that the template carries no
   hand-written lint knowledge is [NFR-RUN-0006](requirements.md).

**MUST statements:**

- The `sc-lint.toml` at the repository root MUST set the same `minimum_version` as `template/sc-lint.toml`.
- Rendered `.github/workflows/ci.yml` MUST run lint and tests only through `just lint` and `just test`.

**MUST NOT statements:**

- The recipe name `lint` MUST NOT be changed.
- The recipe name `test` MUST NOT be changed.

### Rationale

sc-lint owns the `just` and lint install, so a generated project picks up
rule changes from sc-lint. The template commits the consumer pin and the
bootstrap file that `sc-lint init --just` expects, and it does not freeze a
hand-written lint policy.

### Success Criteria

1. `template/sc-lint.toml` and the root `sc-lint.toml` each set
   `minimum_version` to `0.8.9`, and `template/.sc-lint/bootstrap.py`
   exists. `template/` contains no placeholder `Justfile` that stands in
   for this install.
2. In a project generated from `wizard/fixtures/sqlite-mcp.json`,
   `just --list` shows `setup`, `lint`, `test`, and `upgrade`. Amended
   2026-12-07: `db-prepare` removed.
3. In that project `just lint` and `just test` exit 0 with no edits.
4. Amended 2026-12-07: the `db-prepare` check is removed with offline
   query data. After customization, repeated native `sc-lint init --just`
   and the public `just setup` and `just upgrade` commands succeed and preserve
   the SDK's custom profiles and edited external boundary policy.
5. The rendered `.github/workflows/ci.yml` has at least one `run:` step that
   is `just lint` and at least one that is `just test`; every `run:` step
   that lints or tests is one of those two; the file contains no direct
   `cargo test`, `cargo clippy` or `cargo fmt` invocation.
6. No maintainer boundary manifests, clippy, rustfmt, deny, custom rules or
   `just` modules are copied. The sole fresh-install policy exception is
   configuration-derived application crate/edge inventory (ADR-RUN-0005).


Current invocation contract, for repository and consumer:

```toml
[[tool.sc-lint.lint]]
name = "sc-boundary"
command = ["sc-lint", "lint", "sc-boundary", "--root", ".", "--config", "sc-lint.toml"]
[[tool.sc-lint.lint]]
name = "sc-portability"
command = ["sc-lint", "lint", "sc-portability", "--root", ".", "--config", "sc-lint.toml"]
[[tool.sc-lint.lint]]
name = "sc-runtime"
command = ["sc-lint", "lint", "sc-runtime", "--root", ".", "--config", "sc-lint.toml"]
[tool.sc-lint.lint_profiles]
default = ["fmt", "clippy", "sc-boundary", "sc-portability", "sc-runtime"]
full = ["fmt", "clippy", "sc-boundary", "sc-portability", "sc-runtime"]
```

Fresh generation derives inventory only from selected application crates and
allowed direct edges (ADR-RUN-0303), omitting disabled store/MCP components.
After setup it is consumer-owned: later setup/upgrade and repeated
`sc-lint init --just` must preserve policy edits, analyzer declarations, both
profiles (Amended 2026-12-07: `db-prepare` removed). Bootstrap execution receipts must identify all three
exact analyzer commands and zero statuses; TOML inspection alone is insufficient.
ADR-RUN-0005 records the active contract. Native repeated initialization
must succeed while preserving customized consumer files. Historical Phase C
evidence records the 0.8.4 exit-3 behavior and remains unchanged.

---

## REQ-RUN-0309: Generated daemon initialises `sc-observability` directly

**Status:** Active  
**Version:** 1.1.1
**Last Updated:** 2026-12-27

### Requirement Statement

This applies to `crates/daemon` of a project rendered from `template/`.
`sc-observability` is the SC logging crate.

Point 1: For the initial 0.1.1 release, `crates/daemon/Cargo.toml` MUST use real
registry `sc-observability = "=1.5.0"` and
`sc-observability-types = "=1.5.0"`; root/generated lock evidence proves
matching registry identity. The temporary contract is defined once in
`sc_command::observability`, with a private inline generated LoggerAdapter.
[ADR-RUN-0017](architecture.md#adr-run-0017-initial-release-observability-shim)
specifies the exact pin, panic dispositions, dependency and removal policy.
Future published upstream trait/direct Arc proof is a cleanup gate.
Point 2: `crates/daemon/src/main.rs` MUST perform these three steps, in this order:
1. load the project's configuration with `sc-config` into the project's
   own config struct; on error, report it and return a failure exit code
   without panicking;
2. initialise `sc-observability` by calling it directly, passing plain
   values taken from the loaded config (its logging section); if the
   initialisation call returns a guard value, bind it to a variable that
   lives until `main` returns;
3. assemble and run the daemon with `sc_runtime::Daemon::builder(...)`.

Amended 2026-12-27 (phase-m pass 4): the sample loads configuration with
`sc_config::load(AppName::new("my-app")?)`, where `AppName` is
`sc_config::AppName` ([ADR-RUN-0010](architecture.md)).

The shape below fixes the ownership and lifetime, while the generated
`daemon::observability` module owns the detailed settings conversion:

```rust
let cfg: AppConfig = match sc_config::load(AppName::new("my-app")?) {
    Ok(cfg) => cfg,
    Err(e) => return report(e),
};
let app = sc_transport::AppName::new(APP_NAME)?;
let log_root = resolve_log_root(&cfg, &app)?;
let observability = daemon::observability::Observability::build(
    APP_NAME,
    log_root,
    &cfg.logging,
)?; // generated main maps this to DAEMON.OBSERVABILITY
let logger = observability.logger();
let result = sc_runtime::Daemon::builder(&app, &cfg.daemon)
    .logger(logger.clone())
    /* .stores(...).routes(...).mcp(...) */
    .run()
    .await;
drop(logger);
let shutdown = observability.shutdown();
prefer_run_error(result, shutdown)?;
```

Point 3: No library crate may initialise, wrap or depend on
`sc-observability` or its OpenTelemetry export crate
`sc-observability-otlp`; the forbidden edges are owned by
[REQ-RUN-0005](requirements.md). The only observability dependency inside
library crates is registry `sc-observability-types`: command temporarily
pins `=1.5.0`, runtime/cron use compatible `1.5.0`, and root lock resolution
is exact registry 1.5.0. Runtime/cron receive the command-owned neutral port;
no library wraps or links the full logger. Types remain forbidden on
config/transport.
`DaemonNotRunning` is the `sc-transport` code `DAEMON.NOT_RUNNING` with
the endpoint; its cause is the `sc_error::Error` source and its remedy is
the code's hint (amended 2026-12-27, phase-m, ANC-002, ruling pyr R1). It
reaches the generated CLI as `sc_error::Error` through `?`, with no
string-to-`OpError` constructor ([ADR-RUN-0004](architecture.md)).
Point 4: The template MUST NOT add OpenTelemetry export. A project that wants it
adds `sc-observability-otlp` to its own `daemon` crate.
Point 5: The template MUST NOT contain a bridge from the `tracing` crate into
`sc-observability`. Phase B resolves the earlier open question in favor of
direct injected `LogEvent` emission; no tracing bridge is added.

The Phase B composition contract fixes the concrete path: the generated
daemon crate defines `AppConfig`; its `observability` module builds
`LoggerConfig::default_for(ServiceName::new(APP_NAME)?, log_root)`, applies
the generated logging settings, and calls `LoggerBuilder::build`. It retains
the resulting `Arc<Logger>` until all injected handles have drained and then
consumes the generated `Observability` owner with `shutdown(self)`.

**MUST statements:**

- For the initial 0.1.1 release, `crates/daemon/Cargo.toml` MUST pin registry `sc-observability` and `sc-observability-types` to `=1.5.0`.
- `crates/daemon/src/main.rs` MUST initialise `sc-observability` after loading the configuration and before calling `sc_runtime::Daemon::builder`.

**MUST NOT statements:**

- The template MUST NOT add OpenTelemetry export.
- The template MUST NOT contain a bridge from the `tracing` crate into `sc-observability`.

### Rationale

`sc-observability` is the SC logging standard, so every generated daemon uses
it. It is initialised by the project's own `main.rs`, not hidden inside
`sc-config` or `sc-runtime`, so that those two crates stay usable by programs
that do not use `sc-observability`, and so the observability crates can
release independently of them. Config is loaded first because logging
settings come from config; the daemon is assembled last so that its start-up
is logged.

### Success Criteria

1. Rendered `crates/daemon/Cargo.toml` lists the caret-compatible requirement
   `sc-observability = "=1.5.0"` and types `=1.5.0`, lists no OpenTelemetry
   crate, and proves the actual registry pair exactly at 1.5.0 under ADR-RUN-0017.
2. In rendered `crates/daemon/src/main.rs`, the `sc-config` load call comes
   before `daemon::observability::Observability::build`, which comes before
   `Daemon::builder`. The named `Observability` owner lives until runtime and
   scheduler workers have drained and every injected handle has been dropped;
   `shutdown(self)` is then called exactly once. There is no anonymous guard,
   library-owned construction, or second logger.
3. In the `randlee/sc-runtime` repository, for each library
   crates, `cargo tree -p <crate> -e normal --prefix none` prints no line
   beginning with `sc-observability ` or `sc-observability-otlp ` (the name
   followed by a space). A line beginning with `sc-observability-types ` is
   expected under `sc-command` and does not match those two names. The
   same command on `sc-config` and `sc-transport` prints no line beginning
   with `sc-observability-types `. `sc-runtime` and `sc-cron` follow the
   direct types-only rule in [REQ-RUN-0005](requirements.md) criterion 2.
4. `grep -rn 'tracing' template/crates/daemon` finds no bridge or subscriber
   set-up code.
5. Rendered `main.rs` contains no `unwrap`, `expect` or `panic!` on the
   config load path.

---

## REQ-RUN-0310: Generated `cli` and `daemon` accept `--endpoint`

**Status:** Active  

### Requirement Statement

This applies to the `cli` and `daemon` crates of a project rendered from
`template/`. The "endpoint" is where the daemon listens: a Unix domain socket
path or a TCP address. The `sc-transport` crate exposes one endpoint resolver
([REQ-TRN-0001](sc-transport/requirements.md)) that picks the first of these
sources that supplies a value:

| Order | Source |
|---|---|
| 1 | the value of the `--endpoint` command-line option |
| 2 | the value of the `SC_ENDPOINT` environment variable |
| 3 | the endpoint in the project's configuration |
| 4 | the platform default: on macOS and Linux the socket `<instance-root>/daemon.sock`; on Windows TCP on `127.0.0.1` with the port from configuration |

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](sc-transport/requirements.md)).

1. The generated `cli` binary and the generated `daemon` binary MUST each
   accept a global command-line option `--endpoint <value>`. "Global" means
   it is accepted with every subcommand of that binary.
2. Each binary MUST obtain its endpoint only from the `sc-transport`
   resolver. It MUST give the resolver the `--endpoint` value (or "absent"),
   the `SC_ENDPOINT` value, and the endpoint from its loaded configuration,
   so that the resolver applies the order above. The resolver accepts the
   `SC_ENDPOINT` value as an explicit input; a convenience form of the
   resolver that reads it with `std::env::var_os` may be used instead.
3. Neither binary may compute an endpoint itself. Template code MUST NOT
   join a socket file name onto a directory, choose a default port, or
   apply its own precedence between the sources.
4. `cli` passes the resolved endpoint to the `sc-transport` client.
5. `daemon` does not bind a listener itself. It MUST place the `--endpoint`
   value into the `DaemonConfig` value it passes to
   `sc_runtime::Daemon::builder(...)`, together with the configured endpoint
   and any explicit instance root. `run()` then resolves the bind endpoint
   through the same `sc-transport` resolver
   ([REQ-RT-0008](sc-runtime/requirements.md)).
6. The endpoint and instance-root part of the project's configuration MUST
   be a `Deserialize` type exported by `sc-transport` with default features.
   `cli` uses that type in its configuration, because `cli` MUST NOT depend
   on `sc-runtime` and so cannot name `DaemonConfig`.

This requirement is decided in this document. The sc-runtime design names the
override ("`--endpoint` flag or `SC_ENDPOINT`") and shows `cfg.endpoint` in
its CLI sketch, but does not oblige the template to implement them.

The `DaemonConfig` fields that carry these values are decided.
`transport` is flattened `sc_transport::TransportConfig` and holds the
configured `endpoint`, `instance_root`, and `tcp_port`. `endpoint_flag` is
`Option<String>` for the `--endpoint` text the project's `main` already
parsed ([REQ-RT-0001](sc-runtime/requirements.md),
[ADR-RT-0001](sc-runtime/architecture.md)).

The `sc-transport` configuration type of obligation 6 is `TransportConfig`.
The resolver is
`resolve_endpoint(&AppName, flag: Option<&OsStr>, environment: Option<&OsStr>, &TransportConfig)`
and `resolve_endpoint_from_env`, which reads only
`std::env::var_os("SC_ENDPOINT")`. Endpoint text is `uds:<path>` and
`tcp:<socket-addr>` ([REQ-TRN-0001](sc-transport/requirements.md)).

**OPEN:** whether the binaries also accept an option for an explicit instance
root is not decided.

### Rationale

The daemon and the CLI are separate binaries with no run-time coordination.
If either computes the endpoint its own way, they stop meeting as soon as
one source is set. Requiring both to go through the one resolver makes that
impossible. The override also is what lets a test point the generated CLI at
an isolated `DaemonFixture` daemon: the three-surface tests of
[REQ-RUN-0201](requirements.md), [REQ-RUN-0202](requirements.md) and
[REQ-RUN-0203](requirements.md) all depend on it. Everyone who runs more
than one instance of a generated daemon, and every test author, is affected.

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated
machine, never on a developer's host
([NFR-RUN-0010](requirements.md)).

Criteria 1 to 3 are focused, host-safe parser/resolver tests with no daemon
and no child process. They assert the boundary between generated argument
parsing and `sc-transport` without prescribing the CLI's internal helper
functions or test-generation architecture. The precedence logic itself is
tested in `sc-transport` ([REQ-TRN-0001](sc-transport/requirements.md)).

1. A unit test in the generated `cli` crate parses a command line containing
   `--endpoint <value>` and asserts that the inputs the CLI hands to the
   `sc-transport` resolver carry that value as the explicit flag value.
2. A unit test gives the CLI's resolver call an `SC_ENDPOINT` value through
   an explicit environment input, with no `--endpoint` option, and asserts
   the resolved endpoint is that value; a third case gives both and asserts
   the `--endpoint` value wins.
3. The same three cases are asserted for the generated `daemon` binary's
   argument handling: the `DaemonConfig` it builds carries the `--endpoint`
   value.
4. Conditional on the OPEN above on whether the binaries accept an option
   for an explicit instance root: a Unix-only test starts the generated `daemon`
   binary with a fresh tempdir as its instance root and with
   `--endpoint <socket path inside that tempdir>`, waits until that socket
   file exists, and runs the CLI with the same `--endpoint` value; the
   command reaches the daemon, and `daemon.lock` exists inside that tempdir.
   The test then stops the daemon. Until that OPEN is decided this criterion
   is not run, because starting the binary without an explicit instance root
   would lock the developer's real one
   ([NFR-RUN-0005](requirements.md)).
5. `<cli> --help` and `<daemon> --help` each list `--endpoint`.
6. `grep -rn 'daemon\.sock' template/crates` prints nothing, and inspection
   of `template/crates/cli` and `template/crates/daemon` finds every endpoint
   value produced by a call into `sc_transport`.

---

## REQ-RUN-0311: Generated agent documents state the daemon-testing rule

**Status:** Deferred — follows generated test architecture

**Disposition (2026-09-21):** The process-isolation safety rule remains Active
in NFR-RUN-0010, but prescribing generated agent-document wording is deferred
with the generated CLI-test layer. Phase A may document the safety rule in
this repository; it does not freeze generated application guidance before the
post-core attribute-generation work is evaluated.

### Requirement Statement

Decided by the owner on 2026-09-20. This applies to the `AGENTS.md` and
`CLAUDE.md` files of a project generated from `template/`, which are rendered
from `template/AGENTS.md.j2` and `template/CLAUDE.md.j2`
([REQ-RUN-0305](requirements.md)). These are the documents an AI agent or a
developer reads before working in the generated project.

Both rendered documents MUST state, in plain language, all of the following:

1. Integration tests that run the daemon as a separate process, that use the
   default instance root, or that involve the service manager or the CLI's
   auto-start, run on an isolated machine: a virtual machine (colima is named
   as the example) or an ephemeral CI runner. They do not run on a
   developer's host, where the project's own daemon may be running.
2. The reason: on a development machine a test daemon collides with the
   daemon in use, and daemons started by tests can be left running.
3. The virtual machine is the escape path. When a test cannot be made safe
   on the host, run it in a virtual machine. Do not create a test daemon (a
   crate, binary or feature that is mostly the daemon but built for tests),
   do not weaken the daemon singleton, and do not add test-only switches to
   daemon code.
4. Tests that run the daemon in-process through
   `sc_runtime::testing::DaemonFixture` on a temporary instance root are safe
   on the host and are the default way to test an operation, provided the
   test keeps its database under that temporary instance root.
5. Tests on the host never run the project's CLI binary, because the CLI
   starts a real daemon by default when it cannot reach one. A CLI command is
   proven by unit tests of its request-construction and rendering functions,
   which need no daemon ([REQ-RUN-0312](requirements.md)).

The template MUST NOT ship a virtual machine definition, a colima
configuration or provisioning scripts in v0.1; the rule itself is stated in
full by [NFR-RUN-0010](requirements.md), and this item only requires that it
reaches generated projects as guidance.

### Rationale

The rule protects against a mistake that is cheap to make and expensive to
undo, and the people most likely to make it are agents and developers working
in a generated project long after generation, who will never read this
repository's requirements. Putting the rule in the documents they do read is
what makes it reach them. It is stated as guidance and not as tooling because
the owner decided that building a virtual machine is not part of v0.1.

### Success Criteria

1. In a project generated from each fixture, `AGENTS.md` and `CLAUDE.md` each
   contain a section on testing the daemon that states points 1 to 5; an
   inspection checks each point against the rendered text.
2. `grep -il "colima" AGENTS.md CLAUDE.md` in the generated project lists both
   files, and `grep -il "test daemon" AGENTS.md CLAUDE.md` lists both files.
3. `find . -iname '*colima*' -o -iname 'Vagrantfile' -o -iname '*.lima.yaml'`
   in the generated project prints nothing.

---

## REQ-RUN-0312: Generated CLI commands are proven by unit tests with no daemon

**Status:** Deferred — architecture reopened

**Disposition (2026-09-21):** The two-pure-function shape was pending owner
confirmation and is not part of the recut Phase A. The intended direction is
attribute-generated CLI testing layered after the reusable core and minimal
generated application exist. The detailed proposal below is preserved as
decision history, not as a binding Phase A implementation contract. Phase A
must still prove the CLI's externally observable interoperability, but it must
not introduce either this helper shape or a speculative attribute framework.

### Requirement Statement

Direction given by the owner on 2026-09-20: one purpose of sc-runtime is to
reduce the complexity of testing a CLI that posts and gets over HTTP, and
because the CLI code and its tests are generated, a command's input and
output can be proven in a simple unit test without a daemon. The shape below
is decided in this document to carry out that direction, and is pending the
owner's confirmation.

This applies to the `cli` crate of a project generated from `template/`, and
to the example commands `widget.create` and `widget.get`
([REQ-RUN-0302](requirements.md)), which are the pattern a project copies.

1. Each CLI command MUST be written as two pure functions with the HTTP call
   between them:
   - request construction: from the command-line arguments to the HTTP
     method, the route path and the JSON body that would be posted (the
     serialised `api-types` request value). In the owner's words: the command
     `my-cli <args>` posts `<expected JSON>` over HTTP, and that is what the
     test asserts;
   - result rendering: from what came back, either the received
     `sc_command::Envelope<T>` or the `sc_transport::TransportError`, to the
     text written to stdout and the process exit status, for both the
     `--json` form and the plain form.
   Neither function may perform I/O, read the environment, or call the
   network.
2. The template MUST ship unit tests for each example command that need no
   daemon, no socket, no network and no child process:
   - given the command-line arguments of a command, request construction
     yields the expected HTTP method and route path, and a JSON body equal,
     compared as JSON, to the expected document written in the test;
   - given a success envelope as JSON text, rendering with `--json` writes
     that envelope unchanged and the exit status is 0;
   - given a failure envelope as JSON text, rendering with `--json` writes it
     unchanged and the exit status is non-zero;
   - given `TransportError::DaemonNotRunning`, rendering produces the
     `DAEMON.NOT_RUNNING` envelope of [REQ-RUN-0202](requirements.md) and a
     non-zero exit status;
   - given any other `TransportError`, rendering produces a failure whose
     code is not `DAEMON.NOT_RUNNING` and a non-zero exit status.
3. These unit tests, together with three things that already exist, are the
   proof that a command works: the HTTP hop is tested in `sc-transport`
   ([REQ-TRN-0005](sc-transport/requirements.md)); the route and its handler
   are tested against a `DaemonFixture` daemon through
   `sc_transport::Client` ([REQ-RUN-0201](requirements.md)); and the request
   and response types are the same `api-types` structs on both sides, checked
   by the compiler ([ADR-RUN-0302](architecture.md)).
4. A test that may run on a developer's host MUST NOT run the CLI binary at
   all (decided in this document). Every test that executes the CLI binary
   is a daemon-process test and runs only on an isolated machine
   ([NFR-RUN-0010](requirements.md)), because the binary auto-starts a daemon
   by default. Where a host-run test needs the CLI's path to a fixture
   daemon, it calls the command's request-construction function, sends the
   result with `sc_transport::Client`, and passes the reply to the rendering
   function, all inside the test process. This never reaches the CLI's
   auto-start ([REQ-RUN-0206](requirements.md)), so it cannot start a daemon
   on the developer's machine ([NFR-RUN-0010](requirements.md)).
5. The template MUST NOT add a mock transport, a transport trait, or any
   other abstraction whose only purpose is to make the CLI testable
   ([NFR-RUN-0004](requirements.md)); the split into two functions is the
   whole mechanism.
6. One end-to-end run of the real `cli` binary against the real `daemon`
   binary is a daemon-process test and runs only on an isolated machine
   ([NFR-RUN-0010](requirements.md)).

**OPEN:** how the CLI and the daemon are kept to the same route path is not
decided. The request and response types are shared through `api-types`, but
the route string (`/ops/widget.create`) is written once in the daemon's
routes and once in the CLI; either it becomes a shared constant, or the
host-run test of obligation 4 and the end-to-end run of obligation 6 are
what catch a mismatch.  
**OPEN:** the names and signatures of the two functions, and the names of the
unit tests, are not decided; they are pinned with the rest of the template's
example code.

### Rationale

Testing a CLI by running its binary against a running service is slow,
needs a daemon, and on a development machine risks colliding with or leaking
daemons. Almost none of that test is about the CLI: the CLI's own work is
turning arguments into a request and a reply into output. Those two steps are
pure, so a unit test proves them completely, and because the code is
generated the tests are generated with it and every project starts with them.
The parts a unit test does not reach are already proven elsewhere: the
transport by its own crate's tests, the server by fixture tests, and the
agreement between client and server types by the compiler. Splitting into two
functions costs nothing and needs no mocking layer.

### Success Criteria

1. In a project generated from each fixture, `cargo test -p cli` passes with
   no daemon running and with networking unavailable. Once the test names
   are pinned (the OPEN above): its output lists, for `widget.create` and for
   `widget.get`, the five tests of obligation 2.
2. Inspection of `template/crates/cli` finds, for each command, one
   request-construction function and one rendering function, neither of
   which calls `sc_transport`, reads `std::env`, or writes to stdout
   directly; the command's entry point is the only code that does.
3. `grep -rn 'Command::new\|process::Command' template/crates/cli` prints
   nothing outside the auto-start code of
   [REQ-RUN-0206](requirements.md), and no host-run test in the template
   spawns the `cli` binary for any purpose.
4. Inspection of `template/` finds no mock transport and no trait whose only
   implementors are a real transport and a test double.
5. The host-run example test ([REQ-RUN-0302](requirements.md)) exercises the
   CLI leg as obligation 4 describes and passes under `just test`.

---

## REQ-RUN-0313: The store relationship lives in a consumer adaptor

**Status:** Active

### Requirement Statement

The relationship between the local SQLite store and the remote Postgres or SQL store is defined in an adaptor crate on the consumer repository.

### Success Criteria

1. A generated repository that selects the copy pattern or the host-aggregate pattern contains an adaptor crate that names both stores.

## REQ-RUN-0314: The copy adaptor matches the remote schema

**Status:** Active

### Requirement Statement

The copy adaptor is a local SQLite database with the remote schema, for faster or offline access.

### Success Criteria

1. A generated copy adaptor creates the shared remote tables in SQLite.

## REQ-RUN-0315: The host-aggregate adaptor collects many hosts

**Status:** Active

### Requirement Statement

The host-aggregate adaptor is one SQLite database for this host and a Postgres database that aggregates many hosts. The same shape uses MySQL when MySQL is the layout's one sqlx engine. Amended 2026-10-25.

### Success Criteria

1. A generated host-aggregate adaptor documents one SQLite database per host and one Postgres aggregate.

## REQ-RUN-0316: The consumer defines the host rollup

**Status:** Active

### Requirement Statement

The consumer repository defines the rollup from host rows into the Postgres aggregate. The same function shape maps host rows into the MySQL aggregate when MySQL is that engine. Amended 2026-10-25.

### Success Criteria

1. The host-aggregate adaptor has a consumer-owned function that maps host rows into the Postgres aggregate.

## REQ-RUN-0317: `just new` generates the adaptor

**Status:** Active

### Requirement Statement

Adaptor Rust code and models in a new repository are generated by the command `just new` (`scripts/new_project.py`).

### Success Criteria

1. `just new` writes the adaptor crate and its models into the new repository.

## REQ-RUN-0318: The `sc-runtime` library crate does not generate the adaptor

**Status:** Active

### Requirement Statement

The library crate named `sc-runtime` does not generate adaptor code.

### Success Criteria

1. `crates/sc-runtime` contains no generator.

## REQ-RUN-0319: Generation flags name one-sided tables and columns

**Status:** Active

### Requirement Statement

Generation flags name tables and columns that exist on only one of the two stores. A skipped table may be the SQLite table or the SQL-server table.

### Success Criteria

1. Generation input can name a SQLite-only table, a SQL-server-only table, and a column that exists on only one side of a shared table.

## REQ-RUN-0320: One generated implementation per common pattern

**Status:** Active

### Requirement Statement

Every consumer repository uses the same generated implementation of the copy pattern and the same generated implementation of the host-aggregate pattern.

### Success Criteria

1. Two generated repositories that select the same pattern contain the same adaptor implementation.

## REQ-RUN-0321: Each database engine has its own generated code

**Status:** Active

### Requirement Statement

Each database engine's SQL is in that engine's store crate.

### Success Criteria

1. `store-sqlite` contains no Postgres SQL, and `store-postgres` contains no SQLite SQL.

## REQ-RUN-0322: An advanced adaptor is consumer code

**Status:** Active

### Requirement Statement

An adaptor that is neither the copy pattern nor the host-aggregate pattern is written by the consumer from the store building blocks.

### Success Criteria

1. A third adaptor is a file the consumer wrote.

## REQ-RUN-0323: The application schedules store synchronization

**Status:** Active

### Requirement Statement

Store synchronization is scheduled by the consuming application. The adaptor starts no timer.

### Success Criteria

1. The adaptor crate starts no timer. A schedule is registered by application code.

## REQ-RUN-0324: The consumer adaptor moves rows between stores

**Status:** Active

### Requirement Statement

The consumer adaptor moves rows between the local store and the remote store.

### Success Criteria

1. The adaptor crate contains the copy from one store to the other.

## REQ-RUN-0325: The sc-runtime crates do not move rows between stores

**Status:** Active

### Requirement Statement

The sc-runtime crates do not move rows between stores.

### Success Criteria

1. `crates/` contains no store-to-store copy, outbox, or routing policy.

## REQ-RUN-0326: Database layouts of a new application

**Status:** Active

### Requirement Statement

A new application is created with no database, with SQLite only, with one sqlx SQL engine only, or with SQLite plus one sqlx SQL engine.

sqlx 0.9 ships drivers for SQLite, Postgres, and MySQL. Postgres and MySQL are the SQL engines. A later sqlx driver is another engine in this set. The layouts are:

| Layout | Stores |
|---|---|
| no database | none |
| SQLite only | `store-sqlite` |
| Postgres only | `store-postgres` |
| MySQL only | `store-mysql` |
| SQLite and Postgres | `store-sqlite` and `store-postgres` |
| SQLite and MySQL | `store-sqlite` and `store-mysql` |

A layout with both stores renders the adaptor in [ADR-RUN-0305](architecture.md). A layout with one store renders that store and no adaptor. A layout with no database renders no store crate and no adaptor.

Phase b generates all six layouts, the store pairing, and the adaptor. Postgres and MySQL are the same wave so the pairing is not hardened on one remote engine.

### Success Criteria

1. `wizard/answers.schema.json` accepts each layout in the table.
2. Generating each layout renders the stores in that row, and renders the adaptor only when the row has two stores.
3. A layout whose store crate does not exist yet fails in `scripts/new_project.py` before `cargo generate` runs.

## REQ-RUN-0327: Paired stores use the same schema or a similar schema

**Status:** Active

### Requirement Statement

Two stores in one application use the same schema or a similar schema.

### Success Criteria

1. The copy pattern generates the same schema on both stores. The host-aggregate pattern generates a similar schema, with tables or columns that exist on only one side.

## REQ-RUN-0328: Paired stores share a trait or use a trait per store

**Status:** Active

### Requirement Statement

Two stores in one application use one shared trait or a different trait per store.

### Success Criteria

1. A generated pair names one trait that both stores implement, or a trait for each store.

## REQ-RUN-0329: A generated package name carries the project name

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-10-25
**Last Updated:** 2026-12-25
**Owner:** Rand Lee

### Requirement Statement

A generated crate's package name is the project name, a hyphen, and its role. Every generated package that is published uses that prefix. `<project>-api-types` is the non-database types crate. `<project>-schema` is the schema crate.

**MUST statements:**

- Two projects generated with different project names MUST have no generated package name in common.

### Rationale

This record is [ADR-RUN-0305](architecture.md) point 12 (owner, 2026-10-25). A project-prefixed package name keeps generated packages from different projects distinct on crates.io; [REQ-RUN-0384](staging/REQ-RUN-0384/requirements.md) states the exact package and `[lib]` names. Amended 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn): the non-database types crate is `<project>-api-types`; version 1.1.0 adds the Raptor header fields, this Rationale section and the MUST statement, which restates the record's own success criterion.

### Success Criteria

1. Two projects generated with different project names produce no package name in common.

## REQ-RUN-0330: Row structs live in the schema crate

**Status:** Active

### Requirement Statement

Row type structs are in the schema crate. The types crate is for non-database types.

The adaptor depends on `<project>-schema`. Each store crate still holds that engine's SQL, generated from the schema crate.

### Success Criteria

1. The schema crate contains the row structs.
2. The types crate contains no database row struct.
3. The adaptor crate depends on the schema crate.

## REQ-RUN-0331: General database commands are a disableable bootstrap

**Status:** Active

### Requirement Statement

The template ships general database commands on the CLI, MCP, and HTTP, including `delete row <table> <id>`. The consumer can disable that surface. An application command calls the same backend operation through its own CLI command, MCP tool, and HTTP route.

A layout with no database renders none of these commands.

### Success Criteria

1. A generated project with a store registers `delete row <table> <id>` on the CLI, on MCP, and over HTTP.
2. A flag removes those three commands.
3. An application command calls the same delete operation through its own CLI command, MCP tool, and HTTP route.

## REQ-RUN-0333: Generated applications use storage traits and one table management function

**Status:** Proposed
**Version:** 0.4.1
**Created:** 2026-12-02
**Last Updated:** 2026-12-24
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- Outside a custom query or a Python script endpoint, a generated application MUST store its rows only through the storage traits.
- A custom query of a generated application MUST run its raw SQL only through the raw SQL seam.
- A generated application MUST run every table statement through one table management function.
- With the cron option, a generated application MUST pass its application database to the cron scheduler.

### Rationale

Plan item 9 gives generated applications one storage path and one table management point.

Amended 2026-12-23 in phase-l (owner-approved amendment, architect ruling R2): a custom query is application Rust code that runs its own SQL in the same transaction as typed store calls, which the storage traits cannot express. On SQLite its writes run on the `SharedDb` transaction and its reads run in `SharedDb::read_snapshot_async`, through the `SqlReader` and `SqlWriter` seam of `sc-runtime-db-sqlite` (REQ-DBSQ-0101); on Postgres and MySQL it runs through the raw SQL methods of REQ-DBSX-0004, which serve application Rust code, not scripts. Every other row read and write stays on the storage traits. Amended 2026-12-24 (architect ruling, pyr, plan critical review s5-c5): this paragraph no longer ties the raw SQL seams to scripts; a Python script runs SQL on its own driver connection (ADR-RUN-0034 point 7).

Amended 2026-12-24 (architect ruling, pyr, 2026-12-24): a Python script endpoint writes rows with raw SQL on the driver connection the application opens and passes to it as `conn` (ADR-RUN-0034 point 7), so it is outside the storage traits like a custom query. The table statements of the generated application stay with the table management function, and the template's example scripts create no tables. This record adds no rule on what a consumer's own script may do.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generated row storage uses the storage traits; the only raw SQL in generated row storage belongs to a custom query and runs through the raw SQL seam.
- [ ] Generated table creation and updates occur in one function.
- [ ] Generated cron setup receives the application database.

## REQ-RUN-0402: Key-set test: schema versus template placeholders

**Status:** Active  

### Requirement Statement

`tests/unit/` MUST contain a unit test that compares two sets of names:

| Set | Where it is read from |
|---|---|
| schema keys | the keys of the top-level `properties` object in `wizard/answers.schema.json` |
| placeholder keys | the names of the template-defined placeholders declared in `template/cargo-generate.toml` |

The test MUST fail when the two sets differ in either direction: a schema key
with no placeholder, or a placeholder with no schema key. The failure message
SHOULD list the names found in only one of the two sets.

The test MUST read both files from the working tree at test time. It MUST NOT
compare against a hard-coded list of names.

The test MUST run as part of `just test` at the repository root.

This test is the single enforcement of the rule that a generation option is
added to `wizard/answers.schema.json` and to `template/cargo-generate.toml`
together.

Placeholders are declared in `template/cargo-generate.toml` as
`[placeholders.<name>]` tables. The key-set test reads those names. A
placeholder's `type` is `string`, `bool`, or `array`. That syntax is
recorded in Active [ADR-RUN-0402](architecture.md), which sprint a-1 proved
(row V3a of [REQ-RUN-0102](requirements.md)). The test still compares the
two key sets in both directions and reads both files from the working tree.

**OPEN:** `cargo generate` receives the project name through its `--name`
argument, not through a template-defined placeholder. Whether the schema's
project-name key is exempt from this comparison, or is also declared as a
placeholder, is not decided. Until it is, "the two sets are equal" is not
defined for that one key; it is defined for every other key.  
**OPEN:** the language and test runner of `tests/unit/` are not decided (the
driver is Python).

### Rationale

The generation driver turns each key of the answers JSON into a value passed
to `cargo generate`, and the template reads those values by placeholder name.
An option present in the schema and missing from the template produces a
template that silently ignores an answer. A placeholder missing from the
schema can never be set by the wizard or by an answers file. The wizard, the
driver and sc-lint all trust the schema, so the drift has to be caught
mechanically.

### Success Criteria

1. `just test` at the repository root runs the key-set test and it passes on
   an unmodified checkout.
2. Adding a property named `zz_probe` to `properties` in
   `wizard/answers.schema.json`, with no other change, makes the test fail.
3. Adding a placeholder named `zz_probe` to `template/cargo-generate.toml`,
   with no other change, makes the test fail.
4. Inspection: the test source contains no literal list of option names.
5. Once the project-name question above is decided: if the key is exempt,
   the test source exempts exactly that one key, read from a single named
   constant, and criterion 4 allows that constant; if the key is a
   placeholder, the test exempts nothing.

---

## REQ-RUN-0403: Answers fixtures and fail-closed validation tests

**Status:** Active  

### Requirement Statement

The directory `wizard/fixtures/` MUST hold one answers JSON file per tested
variant of the template. A variant is one combination of option values that
the template supports. Every file matching `wizard/fixtures/*.json` MUST be a
complete answers object that validates against
`wizard/answers.schema.json`, because template CI generates a project from
every file matching that glob.

`wizard/fixtures/` MUST contain `sqlite-mcp.json`, the variant with
`db = sqlite` and `mcp = true`. It MUST also contain a variant with
`db = sqlite` and `mcp = false`, and a variant whose licence is not `MIT`,
because projects that are not MIT licensed are the reason the licence is an
option. Every fixture MUST state the licence explicitly, including the ones
that use `MIT`, so that a fixture and the wizard's output for the same
choices are equal JSON ([REQ-RUN-0603](requirements.md)). The default is
exercised by [REQ-RUN-0303](requirements.md) criterion 7, not by a fixture.

The repository MUST also hold answers files that must be refused, used only
by unit tests. None of them may match the glob `wizard/fixtures/*.json`.
There are two classes:

| Class | What the file is | What must refuse it |
|---|---|---|
| schema-invalid | Breaks the schema in one way: a missing required key, a value of the wrong type, a `db` value outside the enum (`both` is this class), or a key the schema does not define. | schema validation |
| accepted layout | A complete answers object whose `db` is `postgres`, `mysql`, `sqlite-postgres`, or `sqlite-mysql`. Sprint `b-8` accepts these. v0.1 reserved them. | schema validation accepts the file. Amended 2026-10-25 |

`tests/unit/` MUST contain tests that assert:

- every file matching `wizard/fixtures/*.json` validates against the schema;
- every schema-invalid file fails schema validation;
- the driver `scripts/new_project.py`, given a schema-invalid file through
  `--var-file`, fails closed. Fail closed means: it exits with a non-zero
  status, it does not run `cargo generate`, and it does not create the
  destination directory.

The test that the driver fails closed on `db` equal to `both` is owned by
[REQ-RUN-0303](requirements.md) criterion 4. `postgres` is an accepted value
after sprint `b-8`. Amended 2026-10-25.

No clause of this item depends on the unverified `cargo-generate` mechanics
held in [ADR-RUN-0402](architecture.md): the fail-closed test uses a stub
`cargo` and only asserts that it was not called.

**OPEN:** the directory that holds the refused answers files is not decided.  
**OPEN:** the file name of the `mcp = false` fixture, and the file names of
the refused answers files, are not decided.  
`both` is schema-invalid. `postgres` is accepted by sprint `b-8` and is not
a refused file. Amended 2026-10-25.  
**OPEN:** the language and test runner of `tests/unit/` are not decided (the
driver is Python).

### Rationale

The fixtures are the template's test matrix: each one becomes a generated
project that CI lints and tests. They are also one of the three things handed
to the sc-lint team as the reference for its install packages, the other two
being the schema and the prototype repositories generated from the fixtures.
Failing closed matters because a project rendered from bad answers looks
finished and is wrong.

### Success Criteria

1. A unit test validates every file matching `wizard/fixtures/*.json` against
   `wizard/answers.schema.json` and passes.
2. `wizard/fixtures/sqlite-mcp.json` exists and contains `db` equal to
   `"sqlite"` and `mcp` equal to `true`. Another file in the directory
   contains `db` equal to `"sqlite"` and `mcp` equal to `false`.
3. A unit test validates every schema-invalid answers file and asserts that
   each one is rejected. The set contains at least one file for each of the
   four ways of breaking the schema named in the table.
4. A unit test runs the driver for a destination `<dest>` with
   `--var-file <schema-invalid file>` and a stub `cargo` first on `PATH` that
   records any call. It asserts a
   non-zero exit status, that the stub recorded no call, and that `<dest>`
   does not exist afterwards.
5. `ls wizard/fixtures/*.json` lists no schema-invalid file.
6. Outside `wizard/fixtures/`, the repository holds one schema-invalid
   answers file with `db` equal to `"both"`. A fixture with `db` equal to
   `"postgres"` validates against the schema. Amended 2026-10-25.

---

## REQ-RUN-0501: Generation driver `scripts/new_project.py` pipeline

**Status:** Active  

### Requirement Statement

The repository MUST contain a Python script `scripts/new_project.py`, called
here the driver. The root `justfile` MUST expose it as `just new <dest>`,
where `<dest>` is where the new project is created. The driver and
`scripts/run_wizard.py` live under `scripts/`, outside `template/`, so they
are never copied into a generated project; the repository layout that
guarantees this is owned by [REQ-RUN-0001](requirements.md).

The base driver delivered with the template milestone MUST obtain one complete
answers JSON object from the file given with `--var-file` and then MUST run
these steps in this order:

| # | Step | What the driver does |
|---|---|---|
| 1 | validate | Validates the answers object against `wizard/answers.schema.json`. |
| 2 | values file | Writes the validated answers to a TOML file as one `[values]` table, one entry per answers key. `string`, `bool` and `array` values are supported. |
| 3 | `cargo generate` | Runs `cargo generate --path template --template-values-file <values file> --name <project> --silent` with no terminal prompt. |
| 4 | `sc-compose` | Runs `sc-compose` so that the new project holds `AGENTS.md` and `CLAUDE.md` and no `.j2` file. What is rendered, from which inputs, and the removal of the two `.j2` files are owned by [REQ-RUN-0305](requirements.md); this item owns only the position of the step in the order. |
| 5 | `just lint` | Runs `just lint` in the new project. |
| 6 | `just test` | Runs `just test` in the new project. |

The driver MUST stop at the first step that fails. It MUST then exit with a
non-zero status and MUST write a message to stderr that identifies which of
the six steps failed. It MUST NOT run any later step. When every step
succeeds the driver MUST exit with status 0. Stopping at the first failed
step and naming it on stderr is decided in this document. This paragraph is
the single owner of that behaviour for all six steps, the `sc-compose` step
included.

The driver MUST NOT render any template file itself; rendering is done only
by `cargo generate` and `sc-compose`.

The later wizard milestone extends answer acquisition under
[REQ-RUN-0602](requirements.md). It MUST feed the resulting complete JSON
object through this same validation and six-step pipeline; it does not create
a second driver or a second owner for these steps.

Steps 2 and 3 use the mechanism recorded in Active
[ADR-RUN-0402](architecture.md): the values file is one `[values]` table,
the supported types are `string`, `bool`, and `array`, and step 3 passes
`--template-values-file` and `--silent` so the command runs with no prompt.
Sprint a-1 proved that mechanism on cargo-generate 0.25.1 (rows V3a, V4a,
and V4b of [REQ-RUN-0102](requirements.md)). The six steps, their order, and
the rule that the driver stops at the first failure are unchanged.

**OPEN:** how `<dest>` maps onto `cargo generate`'s `--name` and output
directory arguments is not decided.  
**OPEN:** the exact `sc-compose` command line (how the answers and the two
`.j2` paths are passed) is not decided.  
**OPEN:** where the values TOML file is written, and whether it is deleted
afterwards, is not decided.  
**OPEN:** whether the project-name answer is also written into the `[values]`
table, or is passed only through `--name`, is not decided
([REQ-RUN-0402](requirements.md) owns the question of whether the
project-name key is a placeholder).

### Rationale

The pipeline follows the one already proven in the `p3-nuget-template`
repository: a wizard emits an answers JSON, a schema validates it, a driver
renders the project. Here `cargo-generate` takes the place of that
repository's custom render engine, so no render engine is written. Running
lint and test last means a generated project is known good at birth, and
naming the failed step tells a person or an agent where to look.

### Success Criteria

1. `just --list` at the repository root shows a `new` recipe, and the recipe
   body invokes `scripts/new_project.py`.
2. A driver test runs the driver with `--var-file` on a valid fixture and
   stub executables for `cargo`, `sc-compose` and `just` that record their
   calls. It asserts the recorded order is `cargo generate`, `sc-compose`,
   `just lint`, `just test`, and that the `cargo generate` call contains
   `--path template`, `--template-values-file`, `--name`, and `--silent`.
3. The same test reads the file passed to `--template-values-file` and
   asserts it parses as TOML with a single `[values]` table. Once the
   project-name question above is decided, the table's keys equal the keys
   of the answers object, less the project-name key if that key is passed
   only through `--name`.
4. For each of steps 3 to 6, a driver test makes that step's stub exit
   non-zero and asserts: the driver exits non-zero, stderr identifies that
   step, and no later stub was called.
5. A driver test with an answers file that fails validation asserts that
   stderr identifies the validate step and that no stub was called.
6. The end-to-end run in [REQ-RUN-0503](requirements.md), which generates a
   real project from `wizard/fixtures/sqlite-mcp.json`, exits 0. That the
   project then holds `AGENTS.md` and `CLAUDE.md` and no `.j2` file is
   checked by the criteria of [REQ-RUN-0305](requirements.md).

---

## REQ-RUN-0502: Fully non-interactive mode and tool discovery

**Status:** Active  

### Requirement Statement

The generation driver `scripts/new_project.py` (run as `just new <dest>`)
MUST accept `--var-file <answers.json>`, where the file is a complete answers
JSON object for `wizard/answers.schema.json`.

With `--var-file` the driver MUST NOT read from stdin, MUST NOT show any
prompt, and MUST NOT start the Wyvern wizard. It MUST NOT look for or require
the `wyvern` executable in this mode. Every tool it starts (`cargo generate`
in particular) MUST be started so that it cannot prompt. This item is the
single owner of the rule that `--var-file` never runs the wizard.

`cargo generate` is kept from prompting by `--template-values-file` and
`--silent`, as recorded in Active [ADR-RUN-0402](architecture.md). Sprint
a-1 proved that pair with stdin closed on cargo-generate 0.25.1 (row V4a of
[REQ-RUN-0102](requirements.md)). `--var-file` still never prompts and never
starts the wizard.

The base driver MUST locate `sc-compose` in this order:

| Tool | First | Then |
|---|---|---|
| `sc-compose` | the executable named by the environment variable `SC_COMPOSE`, when set | `sc-compose` on `PATH` |

When a required tool is found in neither place the driver MUST exit with a
non-zero status. It MUST do so before running `cargo generate`, so that no
half-generated project is left behind (the timing is decided in this
document). Its stderr message MUST name
the missing tool and MUST state both ways to supply it: the environment
variable and `PATH`.

The driver MUST NOT contain a hard-coded install path for `sc-compose`.
Wyvern discovery belongs exclusively to [REQ-RUN-0602](requirements.md).

### Rationale

CI and agents generate projects, and neither can answer a prompt or open a
wizard window. The non-interactive mode therefore has no Wyvern dependency.
An environment-variable override lets a machine point at sc-compose when it
is not on `PATH` without the script guessing install prefixes.

### Success Criteria

1. CI runs `just new <dest> --var-file wizard/fixtures/sqlite-mcp.json` with
   stdin closed (`< /dev/null`) on a runner with no `wyvern` installed, and
   the command exits 0.
2. A driver test runs `--var-file` mode with `WYVERN_BIN` unset and no
   `wyvern` on `PATH` and asserts that the run does not fail for that reason.
3. A driver test runs `--var-file` mode with `WYVERN_BIN` set to a stub
   executable that records any call, and asserts that the stub was never
   called.
4. A driver test sets `SC_COMPOSE` to a stub executable, puts a different
   stub named `sc-compose` on `PATH`, and asserts that the one named by
   `SC_COMPOSE` was called.
5. A driver test with `SC_COMPOSE` unset and no `sc-compose` on `PATH`
   asserts a non-zero exit, that stderr contains `sc-compose`, `SC_COMPOSE`
   and `PATH`, and that `cargo generate` was not called.
6. Inspection: `scripts/new_project.py` contains no absolute path to
   `sc-compose` and no Wyvern invocation or discovery logic.

---

## REQ-RUN-0503: A generated project is green with no edits

**Status:** Active  

### Requirement Statement

This item owns the definition of "green with no edits" and applies it to one
answers fixture. [REQ-RUN-0701](requirements.md) applies the same sequence to
every fixture in CI, and [REQ-RUN-0702](requirements.md) requires it at the
release commit; neither restates it.

Running `just new <dest> --var-file wizard/fixtures/sqlite-mcp.json` from the
root of a clean checkout of this repository MUST exit 0 and MUST create a
project at `<dest>`. `wizard/fixtures/sqlite-mcp.json` is the answers fixture
with `db = sqlite` and `mcp = true`.

In that project, with no file added, changed or deleted after generation,
the next commands MUST exit 0 in this order: `just setup`, then `just lint`,
then `just test`, then `just build-cli`, then `just build-daemon`. `just setup`
installs the sc-lint 0.8.4 consumer and is not a source edit. This sequence
(`just new` with `--var-file`, then `just setup`, then `just lint`, then
`just test`, then `just build-cli`, then `just build-daemon`, with nothing
written to the project in between) is what "green with no edits" means.

`just test` in the generated project MUST include the template's example
operation test, which calls `widget.create` and `widget.get` through REST,
MCP and the CLI against a daemon started by
`sc_runtime::testing::DaemonFixture`.

The generated project MUST resolve the crates `sc-config`, `sc-transport`,
`sc-command` and `sc-runtime` without any manual step. Before those crates
are published to crates.io, a `[patch.crates-io]` entry or a git tag supplies
them; that allowance, and the undecided question of who writes the
`[patch.crates-io]` entry, are owned by [REQ-RUN-0003](requirements.md).

`just new` renders the project with `cargo generate`. Conditional `ignore`,
`exclude`, and a values file that runs with no prompt are recorded in Active
[ADR-RUN-0402](architecture.md). Sprint a-1 proved them (rows V3a, V3b, V4a,
and V4b of [REQ-RUN-0102](requirements.md)).

### Rationale

This is the exit gate for the template in the minimum viable product. The
first thing a new project does must not be fixing the scaffold, and an agent
that generates a project must be able to trust that a red build is its own
doing.

### Success Criteria

These criteria are met by the `sqlite-mcp` entry of the fixture-matrix
workflow of [REQ-RUN-0701](requirements.md); no separate CI job is required.

1. A CI job runs `just new "$RUNNER_TEMP/app" --var-file
   wizard/fixtures/sqlite-mcp.json` and the command exits 0.
2. The same job then runs `just setup` immediately before `just lint` in
   `$RUNNER_TEMP/app`. `just setup` installs the consumer tool and does not
   edit source. It exits 0.
3. The same job then runs `just lint` in `$RUNNER_TEMP/app` with no step in
   between that writes to that directory, and it exits 0.
4. The same job then runs `just test` in `$RUNNER_TEMP/app`, and it exits 0.
   `just test` includes the observability grep: `crates/daemon` requires
   `sc-observability` at exact registry 1.5.0 under ADR-RUN-0017, does not require `sc-observability-otlp`, and
   the logging-crate token does not match `sc-observability-types`.
5. The same job then runs `just build-cli` in `$RUNNER_TEMP/app`, and it
   exits 0. That recipe includes `cargo tree -p <project>-cli -e normal --prefix none`.
   Amended 2026-10-25.
6. The same job then runs `just build-daemon` in `$RUNNER_TEMP/app`, and it
   exits 0. That recipe includes `cargo tree -p <project>-daemon -e normal --prefix none`
   and an automated normal-dependency ancestry check. `tempdir` is forbidden.
   `tempfile` is allowed only as the existing direct normal dependency of the
   qualified `sc-cron` package for private Python-hook scratch directories;
   every normal path from the daemon to that package must pass through `sc-cron`.
   A direct daemon dependency or any other direct/transitive ancestry fails.
   Daemon instance roots, endpoints, locks and application database paths must
   still never use a temporary-directory API in production.
   Amended by the approved selected-cron clarification of 2026-11-06.
7. The `just test` output lists the example operation test as run and passed,
   not skipped or filtered out.

---

## REQ-RUN-0601: A Wyvern wizard built by copy and edit

**Status:** Active  

### Requirement Statement

The repository MUST contain a Wyvern wizard that collects the generation
options from a person. Wyvern is the tool that shows a wizard's HTML pages
and prints the collected data as JSON on stdout when the person finishes. The
wizard consists of:

| Path in this repository | What it is |
|---|---|
| `wizard/wizard.json` | the Wyvern wizard descriptor |
| `wizard/pages/*.html` | the wizard pages |
| `wizard/pages/wizard-answers.js` | the helper script shared by the pages |
| `wizard/pages/wizard-page.css` | the stylesheet shared by the pages |

The wizard MUST be made by copying the working wizard of the private
repository `Radiant-Vision-Systems/p3-nuget-template` (read at commit
`9ef4d03`) and editing it. The files to copy are
`.scaffold/wizard/wizard.json`, `.scaffold/wizard/pages/*.html`,
`.scaffold/wizard/pages/wizard-answers.js` and
`.scaffold/wizard/pages/wizard-page.css`. The edit MUST change the fields and
lists on the pages so that they match the options defined in
`wizard/answers.schema.json` as that schema stands when the wizard is built.
The wizard MUST NOT be written from scratch.

The number of pages and their file names are not constrained.

The wizard MUST offer an input for every option in the schema and MUST NOT
offer an input for anything the schema does not define.

The wizard lives under `wizard/`, outside `template/`, so no wizard file is
rendered into a generated project. The repository layout that guarantees this
is owned by [REQ-RUN-0001](requirements.md); this item checks the result for
the wizard's files only (criterion 5).

### Rationale

The `p3-nuget-template` wizard is a working example that is already driven by
an answers schema, so the work here is an edit of about one to two hours, not
a build. Keeping `wizard/` beside `template/` and not inside it means nothing
has to be deleted from a generated project after rendering.

### Success Criteria

1. `wizard/wizard.json`, at least one `wizard/pages/*.html`,
   `wizard/pages/wizard-answers.js` and `wizard/pages/wizard-page.css` exist.
2. Every page file referenced from `wizard/wizard.json` or from another page
   exists under `wizard/pages/`.
3. Manual check on a machine with Wyvern installed: `just new <dest>` with no
   `--var-file` opens the wizard, every schema option can be set, and
   finishing the wizard generates a project at `<dest>`.
4. `grep -ri "nuget" wizard/wizard.json wizard/pages/` prints nothing, which
   shows the copied fields were edited.
5. In a project generated from every file in `wizard/fixtures/*.json`,
   `find <dest> -name 'wizard.json' -o -name 'answers.schema.json' -o -name
   'wizard-answers.js' -o -name 'wizard-page.css'` prints nothing.

---

## REQ-RUN-0602: Driver entry modes: wizard, `--prefill`, `--var-file`

**Status:** Active  

### Requirement Statement

The generation driver `scripts/new_project.py` (run as `just new <dest>`)
MUST support exactly three ways of obtaining the answers JSON object:

| Mode | Command line | Behaviour |
|---|---|---|
| interactive | neither `--var-file` nor `--prefill` | The driver runs the Wyvern wizard described by `wizard/wizard.json`. The person types every answer. |
| prefill | `--prefill <json>` | `<json>` is a partial answers object, typically written by an agent as its best guess. The driver merges it into the `config.prefill` object of the wizard descriptor and then runs the wizard, so the person reviews and corrects the values and does not type them. |
| non-interactive | `--var-file <json>` | `<json>` is a complete answers object. The wizard is not run in this mode; that rule and its test are owned by [REQ-RUN-0502](requirements.md). |

In all three modes the answers object MUST then be validated against
`wizard/answers.schema.json` and passed through the same generation steps.
No later step may behave differently depending on which mode supplied the
answers.

Wizard acquisition is an extension owned by this requirement. It MAY add
entry-mode selection to `scripts/new_project.py` and SHOULD reuse
`scripts/run_wizard.py` from `p3-nuget-template` with as few changes as
possible. Wizard code MUST locate Wyvern first through `WYVERN_BIN`, when set,
then as `wyvern` on `PATH`; if neither exists it MUST fail before
`cargo generate`, name `wyvern`, `WYVERN_BIN`, and `PATH` on stderr, and leave
no destination. Neither script may contain a hard-coded Wyvern install path.

Prefill values are suggestions only. The answers that are validated and used
are the ones the wizard returns after the person finishes it.

When the wizard ends without the person finishing it, the driver MUST NOT run
`cargo generate`. This rule is decided in this document.

When `--prefill` and `--var-file` are both given, `--var-file` wins. The
wizard does not start and the prefill file is not read.

A `--prefill` key that the schema does not define is dropped, with a warning
on stderr. The on-disk `wizard/wizard.json` is not modified. The reference
script in `p3-nuget-template` drops such keys the same way.

When the person cancels or dismisses the wizard, the process exits non-zero.
The last stderr line is `GEN.WIZARD_CANCELLED`. The driver does not run
`cargo generate` and does not create the destination. A missing Wyvern binary
is `GEN.TOOL_MISSING`; the cause names `wyvern`, `WYVERN_BIN`, and `PATH`.
A runner-side schema reject is `GEN.SCHEMA_INVALID`. A runner-side
project-name reject is `APP.INVALID_NAME`. These are the same inventory rows
as [ADR-RUN-0401](architecture.md).

### Rationale

These are the three modes already proven in the `p3-nuget-template`
repository: a person answers, an agent guesses and a person reviews, or an
agent or CI supplies everything with no person present. All three produce the
same answers JSON, which is why nothing after validation needs to know which
one was used.

### Success Criteria

Each test replaces Wyvern with a stub executable named through the
`WYVERN_BIN` environment variable. The stub records the descriptor file it
was given and prints a canned finished-wizard result.

1. Interactive mode: a driver test runs with no `--var-file` and no
   `--prefill`. It asserts that the stub was called once and that the answers
   passed to `cargo generate` equal the answers in the stub's canned result.
2. Prefill mode: a driver test runs with `--prefill p.json`, where `p.json`
   sets one option. It asserts that the descriptor the stub received has that
   option and value under `config.prefill`.
3. Prefill mode: the same test asserts that the answers passed to
   `cargo generate` equal the stub's canned result, not the prefill file.
4. Non-interactive mode: a driver test runs with `--var-file` on a valid
   fixture. It asserts that the answers passed to `cargo generate` equal the
   fixture. (That the Wyvern stub is never called in this mode is asserted by
   the criteria of REQ-RUN-0502.)
5. A driver test whose stub prints a cancelled-wizard result asserts that
   `cargo generate` was not called and that the last stderr line is
   `GEN.WIZARD_CANCELLED`.
6. With `WYVERN_BIN` unset and no `wyvern` on `PATH`, interactive mode fails
   before `cargo generate`, the last stderr line is `GEN.TOOL_MISSING`, that
   line names `wyvern`, `WYVERN_BIN`, and `PATH`, and no destination is
   created.
7. Inspection finds no absolute Wyvern path in either driver script.

---

## REQ-RUN-0603: Wizard output equals the equivalent answers fixture

**Status:** Active  

### Requirement Statement

The answers JSON object produced by the Wyvern wizard under `wizard/` MUST
validate against `wizard/answers.schema.json`.

When a person makes the same choices in the wizard as an answers fixture in
`wizard/fixtures/` contains, the wizard's answers object MUST equal that
fixture. Equal means the two parsed JSON values are equal: the same keys,
each with the same value and JSON type. Key order and whitespace do not
matter.

The wizard MUST NOT emit a key that the schema does not define. It MUST NOT
omit a key that the schema requires.

A project generated from the wizard's answers MUST be identical, file for
file, to the project generated from the equal fixture with `--var-file`.

The generated-tree comparison is an automated test. The test stubs Wyvern, so
CI does not need the real binary. It runs the driver once with that stub
returning the answers in one fixture, and once with `--var-file` on the same
fixture, then compares the two generated trees. The comparison excludes
`target/`, the `[patch.crates-io]` checkout patch, `.sc-lint/venv/` (the
local sc-lint install embeds the destination path), and `.sc-compose/logs/`
(the generator log contains timestamps). Success criteria 1 to 3 remain the
check that a machine with Wyvern emits that fixture.

### Rationale

Because the wizard and a hand-written answers file produce the same JSON,
nothing else in the system depends on which one was used. That is what lets
the wizard be built last, slip, or be reshaped without touching the schema,
the template, the driver or CI.

### Success Criteria

1. On a machine with Wyvern installed, run the wizard and choose the project
   name, `db = sqlite`, `mcp = true` and the licence exactly as
   `wizard/fixtures/sqlite-mcp.json` has them. Save the resulting answers
   object to `out.json`.
2. `out.json` validates against `wizard/answers.schema.json`.
3. A comparison of the parsed JSON of `out.json` and
   `wizard/fixtures/sqlite-mcp.json` reports them equal (for example
   `python3 -c "import json,sys; sys.exit(json.load(open('out.json')) !=
   json.load(open('wizard/fixtures/sqlite-mcp.json')))"` exits 0).
4. Generate one project from `out.json` and one from the fixture, both with
   `--var-file`, into two directories. `diff -r` of the two directories,
   ignoring build output, reports no difference.
5. An automated test stubs Wyvern, runs the driver once from that stub with
   the answers in `wizard/fixtures/sqlite-mcp.json` and once with
   `--var-file` on that fixture, and compares the generated trees. Paths
   under `target/`, `.sc-lint/venv/`, and `.sc-compose/logs/` are ignored.
   The `[patch.crates-io]` checkout patch is ignored. Every other file
   matches.

---

## REQ-RUN-0707: Error details never carry secret values

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand

### Requirement Statement

Source: owner decision ANC-006 (Rand, 2026-12-27, docs/plans/phase-m/anchors.json); sc-error 0.2.0 `docs/strategies.md` section 7 "Sensitive data".

**MUST NOT statements:**

- sc-runtime code MUST NOT pass a secret value as a typed parameter to an sc-error constructor.

### Rationale

`sc-error` redacts nothing: `to_json()` sends the message, arguments, details, hints and every source, so a secret passed to a constructor reaches every client that receives the error (sc-error 0.2.0 strategies guide, section 7 "Sensitive data"). Naming the thing, such as the config key, instead of its value keeps the error useful without the secret. Owner decision ANC-006 (2026-12-27) puts every published crate and the template on `sc-error`, so the rule applies to all of them.

### Success Criteria

**Acceptance Criteria:**

- [ ] Review of `crates/*/src` and the template source finds no call to an sc-error constructor whose typed parameter is a secret value; each error about a secret names its config key or credential name instead.
- [ ] A test configures a config value marked secret with a known string, triggers the error about that value, and asserts that neither the error's message nor its `to_json()` output contains the string.
- [ ] A test triggers a connection failure with a connection URL that contains a known password and asserts that the error's `to_json()` output does not contain the password.

### Dependencies

**Related:**

- NFR-RUN-0009
- ADR-RUN-0006

---

## REQ-RUN-0708: sc-error dependency has a minimum version and no upper bound

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-28
**Owner:** Rand

### Requirement Statement

Source: owner decision ANC-004 (Rand, 2026-12-27, docs/plans/phase-m/anchors.json).

**MUST statements:**

- The `sc-error` dependency of each published sc-runtime crate MUST have the version requirement `>=0.2.3`.

### Rationale

The owner chose a minimum version of 0.2.0 with no upper bound (ANC-004, 2026-12-27). A bare `0.2.0` requirement in Cargo means `^0.2.0`, which excludes 0.3.0 and later, so only `>=0.2.0` states no upper bound. Without an upper bound a project can take a newer `sc-error` without waiting for an sc-runtime release.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2, superseding the 0.2.0 floor of ANC-004 because sc-command uses `sc_error::ERROR_SCHEMA`, which 0.2.1 lacks.

Amended 2026-12-28 (phase-m, decision D95, finding .128): floor 0.2.3, because sc-error-http 0.2.2 turns on serde_json features that change every serde_json user in a consumer's build; with the sc-error crates pinned to each other (D94), the 0.2.3 floor excludes that set.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each published sc-runtime crate, `cargo metadata --format-version 1 --no-deps` reports exactly one dependency named `sc-error`, and its `req` field is `>=0.2.3`.

### Dependencies

**Related:**

- NFR-RUN-0009
- ADR-RUN-0006

---

## REQ-RUN-0709: Generated CLI maps failures through sc-error-cli

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Source: owner words ANC-010 and anchor ANC-005 (docs/plans/phase-m/anchors.json).

Amended 2026-12-27 (phase-m P6, architect decision D58, following D29 and D39): sc-error-cli renders to stderr only an error outside an operation, which is an argument error or an error before an operation is chosen. A failure while running a chosen operation, including a transport failure, is an operation failure; under `--json` it is the response envelope on stdout (REQ-RUN-0202).

**MUST statements:**

- The generated CLI MUST set the process exit code of a failed operation to the exit code that sc-error-cli returns for the operation's error.
- The generated CLI MUST write an argument error, or an error raised before an operation is chosen, to stderr by calling sc-error-cli.
- Under `--json`, the generated CLI MUST write an operation failure as the response envelope on stdout.

**MUST NOT statements:**

- sc-command MUST NOT define a mapping from an error to an exit code.

### Rationale

Owner words, ANC-010: "You can build a cli extension as well if it is a
cleaner design." ANC-005: the template depends on sc-error directly, with no
wrapper. One exit-code mapping and one stderr rendering of errors outside an operation, owned by sc-error-cli
(REQ-SEC-0002, REQ-SEC-0003), replace a per-crate table in sc-command.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated-project test runs a CLI command whose operation fails and asserts the process exit code equals the code sc-error-cli returns for that error.
- [ ] The same test, run with `--json`, asserts stdout holds the response envelope with `ok` false and the error's sc-error/1 document in `error`.
- [ ] A generated-project test passes an invalid argument and asserts the command's stderr equals the output sc-error-cli writes for that error.
- [ ] Inspection of the sc-command crate finds no mapping from an error or error class to an exit code.

### Dependencies

**Related:**

- REQ-SEC-0002
- REQ-SEC-0003

---

## REQ-RUN-0713: Generated project crates use sc-error directly

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand

### Requirement Statement

Source: owner decisions ANC-005 and ANC-006 (Rand, 2026-12-26, docs/plans/phase-m/anchors.json). ANC-005 quote: "template depends on sc-error directly; no wrapper or re-export; no opt-out option". ANC-006 quote: "all published crates, template and npm UI". Scope ruling (architect pyr, 2026-12-27, under ANC-005): the rule covers each generated crate that defines an error type or has a fallible public function; a crate with neither gains no `sc-error` dependency. At this commit those are `api-types`, `schema`, each store, the adaptor, `service`, `daemon` and `cli`; `desktop` is not. REQ-RUN-0354's dependency table lists `sc-error` on exactly those rows.

**MUST statements:**

- Each error-bearing generated crate MUST declare its error codes with `error_codes!`.
- Each error-bearing generated crate MUST list `sc-error` as a direct dependency in its `Cargo.toml`.

**MUST NOT statements:**

- A published sc-runtime crate MUST NOT re-export `sc-error`.
- The template MUST NOT offer an answer that generates a project without `sc-error`.

### Rationale

The goal of sc-error is to "simplify error passing between crates", and the owner asked that "our consumers use it as well" (ANC-001). A generated project that depends on `sc-error` itself, rather than through an sc-runtime re-export, takes newer `sc-error` releases on its own schedule and uses the same `?` path as the sc-runtime crates. A wrapper error type is already excluded for sc-runtime crates by NFR-RUN-0009, which allows each crate no error type besides its generated enum and `sc_error::Error`.

### Success Criteria

**Acceptance Criteria:**

- [ ] For a project generated with each answers fixture, the source of every error-bearing generated crate contains an `sc_error::error_codes!` invocation.
- [ ] For the same projects, `cargo metadata --format-version 1 --no-deps` lists a dependency named `sc-error` for every error-bearing generated crate.
- [ ] `grep -rn "pub use sc_error" crates/*/src` prints no line.
- [ ] The template's answer schema has no question whose answer omits `sc-error` from the generated project.

### Dependencies

**Related:**

- NFR-RUN-0009
- REQ-RUN-0708
- REQ-RUN-0354

---

## REQ-RUN-0714: Each published crate's error codes are documented for consumers

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand

### Requirement Statement

Source: owner decisions ANC-006 and ANC-007 (Rand, 2026-12-26, docs/plans/phase-m/anchors.json). ANC-006 quote: "all published crates, template and npm UI". ANC-007 places "error-code docs" in wave 3.

**MUST statements:**

- For each published sc-runtime crate, the release MUST publish a document that lists every error code in that crate's sc-error Catalog.

### Rationale

A consumer that branches on an error code needs the list of codes each crate can return. The sc-error Catalog of a crate already holds every code its `error_codes!` invocation declares, so documentation built from it lists exactly the codes the crate returns.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each published sc-runtime crate, the release's error-code document for that crate lists exactly the codes in that crate's `codes::CATALOG`.

### Dependencies

**Related:**

- NFR-RUN-0009
- REQ-RUN-0713

---

## REQ-RUN-0715: Upgrade notes for the sc-error/1 wire change

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** Rand

### Requirement Statement

Source: owner decision ANC-003 (Rand, 2026-12-26, docs/plans/phase-m/anchors.json). Quote: "switch the wire form to sc-error/1; npm UI moves in the same phase; upgrade notes".

**MUST statements:**

- The upgrade notes of the sc-error/1 release MUST describe how the CLI, HTTP and MCP response to an operation's error changes.
- The upgrade notes of the sc-error/1 release MUST describe each change a consumer makes to its own code to build against that release.

### Rationale

Replacing `OpError` with the sc-error/1 document is a breaking change for every client that reads a failure response and for every crate that names an sc-runtime error type (ANC-002, ANC-003). Upgrade notes let a consumer make those changes without reading the diff.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sc-error/1 release's upgrade notes show a failed-operation response before and after the change for the CLI, HTTP and MCP.
- [ ] The same upgrade notes list each public error type that the release removes or changes and what a consumer uses in its place.

### Dependencies

**Related:**

- REQ-CMD-0002
- NFR-RUN-0009

---


## NFR-RUN-0001: A CLI never links server-side dependencies

**Status:** Active
**Version:** 0.2.0
**Last Updated:** 2026-12-27

### Requirement Statement

This item is the single owner of the rule that a command-line client does not
depend on the daemon's stack. Other items that touch the rule reference this
one and use its criteria.

Amended 2026-12-27 (phase-m pass 3, D25): the obligations are listed as MUST
and MUST NOT statements so they can be judged. The per-crate `server` gating
is a reference to its owners, not a statement of this record.

"Normal" means the edges `cargo tree -e normal` follows: dev-dependencies and
build-dependencies are outside the rule, so a test inside the `cli` crate may
use server-side crates. The rule applies to the `cli` crate of every
generated project (`crates/cli` in the generated workspace).

The rule is defined for a CLI built as its own cargo selection:
`cargo build -p <cli package>`. In that build cargo resolves features for
the CLI's own dependency graph only.

To make that possible, `sc-transport` and `sc-command` keep their server-side
dependencies (`axum` for both, and also `rmcp` for `sc-command`) behind a
cargo feature named `server` that is off by default. The feature name comes
from the sc-runtime design; that it is off by default is decided in this
document. For `sc-transport`, the `server` gating is owned by
[NFR-TRN-0007](sc-transport/requirements.md), its tests with and without
`server` by [NFR-TRN-0008](sc-transport/requirements.md), and its allowed
third-party dependencies by [NFR-TRN-0001](sc-transport/requirements.md).
For `sc-command`, the `server` gating is owned by
[NFR-CMD-0008](sc-command/requirements.md) and its allowed third-party
dependencies by [NFR-CMD-0001](sc-command/requirements.md).

Sprint a-1 measured both selections and closed this question. The normative
selection is `cargo build -p <project>-cli`. v0.1 rendered that package as
`cli`, and a-6 measured `cargo tree -p cli -e normal` on that package. Sprint
`b-8` renders the package as `<project>-cli` and the daemon package as
`<project>-daemon` ([REQ-RUN-0329](requirements.md)). Amended 2026-10-25. A
workspace-wide build is exempt: under `cargo build --workspace` the CLI graph
may contain `axum`, `rmcp`, and `sqlx` because cargo unifies the `server`
feature. Splitting `sc-transport` and `sc-command` into client and server
crates is rejected for v0.1. a-5 does not run that command. The measurement
is the sprint a-1 evidence record in `docs/architecture.md`.  
Open question: the recipe or command by which a generated project builds and
releases its `cli` binary (so that it is built with `-p`) is not decided. The
public recipes of the sc-lint 0.8.4 install do not include a build recipe.

**MUST statements:**

- The generated `cli` crate MUST depend only on `api-types`, `sc-transport`, `sc-command` and `sc-config` among workspace and sc-runtime crates.

**MUST NOT statements:**

- The normal dependency graph of the generated `cli` crate, built as its own cargo selection, MUST NOT contain `axum`, `rmcp` or `sqlx`, directly or transitively.
- The generated `cli` crate MUST NOT enable the `server` feature of `sc-transport` or `sc-command`.
- The generated `cli` crate MUST NOT have a normal dependency on the `sc-runtime` crate, the `service` crate, the `daemon` crate or any `store-*` crate.

### Rationale

The CLI is a thin HTTP client of the daemon. Linking the daemon's stack would
multiply its build time and binary size. Having `sqlx` available in the CLI
would also make a direct-database shortcut possible, and the daemon must stay
the only process that opens the local database.

### Success Criteria

`<cli package>` is the package name of the generated `crates/cli`.

1. In a project generated from every file in `wizard/fixtures/*.json`,
   `cargo tree -p <cli package> -e normal --prefix none` prints no line
   beginning with `axum ` (the name, then a space), none beginning with
   `rmcp `, none beginning with `sqlx `, and none beginning with
   `sc-runtime `. The resolved tree is the evidence; a manifest that merely
   looks right is not.
2. In the same projects, `cargo build -p <cli package> --release` exits 0,
   and `cargo tree -p <cli package> -e normal --prefix none -f '{p} {f}'`
   prints the lines for `sc-transport` and `sc-command` with no `server` in
   their feature lists.
3. The generated `crates/cli/Cargo.toml` names `sc-transport` and
   `sc-command` without `features = ["server"]`, and names none of
   `sc-runtime`, `service`, `daemon`, `store-sqlite`, `store-postgres` under
   `[dependencies]`.
4. The default-feature trees of `sc-transport` and `sc-command` in this
   repository are checked by the criteria of NFR-TRN-0008 and NFR-CMD-0001,
   in the same `cargo tree` form as criterion 1; they are not repeated here.
5. Workspace-wide builds are exempt, as stated in the Requirement Statement.
   No criterion inspects the `cli` binary produced by `cargo build --workspace`.
   a-6 owns `cargo tree -p <cli package> -e normal`. a-5 does not run it.


Selected `cron_commands` consumers may depend on defaults-only
sc-cron-commands DTOs directly or through api-types. That edge must introduce
no scheduler, SQLite, Tokio, Monty or server dependency; isolated CLI graph
proofs and all other forbidden edges remain binding. `cron_commands=false`
is the generation default; true requires cron and preserves independently
disabled MCP. Schema activation belongs only on selected daemon/service
projection edges, never shared CLI defaults.

---

## NFR-RUN-0002: Async end to end

**2026-10-31 clarification:** ADR-RUN-0017 permits only application-adapter
try_log admission, which has no capacity wait/sink I/O but takes internal locks.
This is not a wait-free guarantee; all other request-path rules below apply.

**Status:** Active  

### Requirement Statement

Every step on the path of a request through a daemon built with these crates
MUST be asynchronous on the Tokio runtime:

| Step | Where it lives in a generated project | Obligation |
|---|---|---|
| REST handler | `crates/daemon/src/routes.rs` | MUST be an `async fn` |
| MCP tool | `crates/daemon/src/mcp.rs` | MUST be an `async fn` |
| service function | `crates/service` | MUST be an `async fn` |
| store query function | `crates/store-sqlite`, `crates/store-postgres` | MUST be an `async fn` that awaits an `sqlx::Pool` |

Code on a request path MUST NOT block a Tokio runtime thread. It MUST NOT
call `block_on`, `std::thread::sleep`, blocking `std::fs` or `std::net` I/O,
or `reqwest::blocking`. The sc-runtime design states only that handler,
service function and sqlx pool are async; this list of prohibited calls is
decided in this document; it is not stated by the sc-runtime design.

The same rule holds for the request path inside the library crates: the code
of `sc-runtime` and `sc-transport` that runs between accepting a connection
and writing its response, and the client `sc_transport::Client`, whose
request methods MUST be `async fn`. Extending the rule to the library crates
is decided in this document; it is not stated by the sc-runtime design.

Bind-time and shutdown-time file operations in the library crates are outside
the request path and are not restricted by this item. Those are the
operations that run once, before the first connection is accepted or after
the last one is closed: removing a stale socket file and setting the socket
file's permissions when `sc-transport` binds
([REQ-TRN-0004](sc-transport/requirements.md)), taking `daemon.lock`, and
removing the socket file during the `sc-runtime` shutdown sequence
([REQ-RT-0005](sc-runtime/requirements.md)). They MAY use `std::fs`.

`sc-config` is synchronous by design and is not on a request path: a process
loads its configuration once at start-up. The decision that everything else
is async on Tokio, with `sc-config` as the exception, is recorded in
[ADR-RUN-0007](architecture.md).

### Rationale

A Tokio worker thread serves many requests. One blocking call in a handler or
a service function stalls every other request scheduled on that worker, and
the symptom (latency spikes under load) is hard to trace back to its cause.

### Success Criteria

1. Inspection of the template: every function in `crates/daemon/src/routes.rs`
   and `crates/daemon/src/mcp.rs` that serves a request, every public function
   in `crates/service`, and every public query function in the store crate is
   declared `async fn`.
2. `grep -rn "block_on\|thread::sleep\|reqwest::blocking" crates/*/src
   template` prints no line in non-test code.
3. Review of the same directories finds no `std::fs` or `std::net` call
   reachable from a request handler.
4. Library request paths: `grep -rn "std::fs\|std::net\|block_on\|thread::sleep"
   crates/sc-transport/src crates/sc-runtime/src` is reviewed, and every
   match outside `#[cfg(test)]` code is in a function that runs only at bind
   time, at start-up or during shutdown; none is reachable from the code that
   serves an accepted connection or from a `sc_transport::Client` request
   method.
5. Every public request method of `sc_transport::Client` is declared
   `async fn`. Sprint a-5 reviewed criteria 4 and 5. `Client::get` and
   `Client::post` are `async fn`. Outside `#[cfg(test)]`, `std::fs` in
   `crates/sc-runtime/src/lock.rs` runs while preparing the instance root and
   taking `daemon.lock` at start-up. `block_on` in
   `crates/sc-runtime/src/testing.rs` drives `run` on the fixture's own thread
   and is not called from a connection handler. `std::fs` and `std::net` in
   `crates/sc-transport/src` resolve an endpoint or bind, replace, or remove a
   socket and its bind lock. `crates/sc-transport/src/client.rs` classifies a
   failed connect from the I/O error kind and the error text. It does not
   call `std::fs` on `Client` request methods. `Client::get` and
   `Client::post` stay `async fn`.

---

## NFR-RUN-0004: Requirements must mean less code

**Status:** Active  

### Requirement Statement

This is a rule for what may be added to the sc-runtime requirements,
architecture and sprint plans.

A requirement or a crate boundary MUST be admitted only if it results in less
code to write across the projects that use sc-runtime. A requirement that can
only be met by writing custom code or an adapter, where a standard tool or
crate already does the job, MUST be rejected or rewritten to use that tool.

sc-runtime standardises build, test, reporting and runtime, which are the
same in every project. It MUST NOT add requirements at the application layer,
where projects legitimately differ.

A sprint deliverable MUST NOT introduce custom code for a job that a standard
tool already does. Examples of jobs already covered by standard tools here:
template rendering (`cargo-generate`), agent-document rendering
(`sc-compose`), the options UI (Wyvern), OpenAPI generation (`utoipa`),
MCP serving (`rmcp`), lint and `just` infrastructure (sc-lint).

### Rationale

The purpose of sc-runtime is to remove hand-assembled code from projects.
A framework that grows its own requirements, adapters and tooling moves that
work into the framework and makes every project learn it. This test is
applied to every proposed addition, including additions to this file. The
decision is recorded in [ADR-RUN-0008](architecture.md), which names this
item and [NFR-RUN-0003](requirements.md) as its enforcement.

### Success Criteria

1. Review of each sprint plan: every deliverable that adds code names the
   standard tool that was considered and why it does not cover the job. A
   deliverable with custom code where a standard tool exists is recorded as a
   finding.
2. Review of each new or changed requirement in the `docs/` requirements
   files: the reviewer can state what code the requirement saves a project
   from writing. A requirement for which no such statement can be made is
   recorded as a finding.

---

## NFR-RUN-0005: Isolated, parallel tests; no fixed paths

**Status:** Active  

### Requirement Statement

Non-test code in `crates/` and in `template/` MUST NOT contain a literal
temporary-directory path (such as `/tmp`) or a literal home-directory path
(such as `/Users/<name>`, `/home/<name>` or `C:\Users\<name>`).

Every test that writes to the filesystem MUST create its own temporary
directory and write only inside it. Every test that starts a daemon MUST
also use that temporary directory as the daemon's instance root. The
instance root is the directory that holds a daemon's `daemon.lock` and
`daemon.sock`. `<instance-root>` is the per-application, per-user directory
resolved by sc-transport, or an explicitly supplied path; its default
location is undecided ([REQ-TRN-0002](sc-transport/requirements.md)). A test
MUST NOT use the instance root of another test or of a daemon the developer
is really running. Tests that start no daemon, such as the `sc-config` tests,
have no instance root and need only the temporary directory.

Tests that start a daemon SHOULD use `sc_runtime::testing::DaemonFixture`,
which starts a daemon on a fresh temporary instance root for one test.

Every test MUST pass when run in parallel with every other test in the same
suite, and when two copies of the whole suite run at the same time on one
machine. A test MUST NOT bind a fixed TCP port.

The sc-runtime design states that tests are isolated and parallel and that
`DaemonFixture` gives each test its own instance root. The specific rules
here are decided in this document: no literal temporary-directory or
home-directory path in non-test code, no fixed TCP port, and two copies of
the whole suite passing at the same time on one machine.

This item governs tests that may run on a developer's host. A test that
starts a daemon as a separate process does not run there at all
([NFR-RUN-0010](requirements.md)).

### Rationale

A fixed path or a shared instance root makes tests interfere with each other
and with a developer's real daemon, whose singleton `daemon.lock` would make
the test daemon refuse to start. `DaemonFixture` exists so that isolation is
the easy path and test suites stay parallel and fast.

### Success Criteria

1. `just test` in this repository passes with the default parallel test
   runner (no `--test-threads=1` in any recipe). `just test` is
   `cargo test --workspace` plus the per-crate default-feature and `server`
   feature runs defined by [REQ-RUN-0004](requirements.md).
2. Two simultaneous `just test` runs from two checkouts on the same machine
   both pass.
3. `just test` in a generated project passes while a daemon of the same
   application is running under the developer's normal instance root.
4. `grep -rn '"/tmp\|/Users/\|/home/\|C:\\\\Users' crates/*/src template`
   prints no line in non-test code.
5. Inspection: every test that starts a daemon obtains its instance root from
   a temporary-directory API or from `DaemonFixture`.

---

## NFR-RUN-0006: The template carries no lint knowledge

**Status:** Active  
**Version:** 1.3.0
**Last Updated:** 2026-12-24

### Requirement Statement

The template commits the sc-lint consumer install of
[REQ-RUN-0307](requirements.md): `template/sc-lint.toml` and
`template/.sc-lint/bootstrap.py`, installed with `sc-lint init --just`.
Public recipes are `setup`, `lint`, `test`, and `upgrade`. The
consumer-owned recipe `db-prepare` survives a later init. Those files and
recipes are owned by [REQ-RUN-0307](requirements.md). The template does not
ship a placeholder `Justfile` and does not hand the install to a later
prototype-handoff.

The narrow fresh-install exception permits configuration-derived application
crate/edge inventory only, as defined in ADR-RUN-0005/0303. It includes only
selected crates and allowed edges, omits disabled store/MCP components, and
becomes consumer-owned after setup. No maintainer manifests, clippy, rustfmt,
deny, custom rules or `just` modules may be copied.

All other excluded infrastructure is owned by the sc-lint project. The
consumer pin is `sc-lint.toml`, not a hand-written clippy, rustfmt, deny,
or `boundaries/` policy.

This requirement restricts `template/` only. It does not restrict how the
sc-runtime repository lints itself, which includes boundary manifests under
`boundaries/<crate>/` enforced through `just lint`
([REQ-RUN-0381](staging/REQ-RUN-0381/requirements.md), [REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md)).

The concrete file list in Success Criteria 1 is decided in this document.

The consumer-owned verification entries are the generated project's own entries in `template/sc-lint.toml`: the lint entries `fmt`, `clippy`, `view-build` and, only when `script_endpoints` is true, `pyright` (which runs `pyright --strict scripts/` on the generated Python scripts), and the test entries `workspace`, `schema-stale`, `ui-unit`, `ui-types`, `parity` and `scripts` (decision run-phase-j.269, as decision run-phase-j.177 did for A5; `scripts`, the generated pytest suite of the script endpoints, amended 2026-12-23 in phase-l; `pyright` amended 2026-12-24 in phase-l, owner ruling, Rand 2026-12-24: "Make sure python runs pyright (type checking) ... all examples must use it", ADR-RUN-0005 point 1).

**MUST NOT statements:**

- The `cargo-generate` template under `template/` MUST NOT contain lint configuration beyond the three REQ-RUN-0307 invocation declarations and the consumer-owned verification entries, including the `pyright` lint entry for the generated Python scripts.
- The `cargo-generate` template under `template/` MUST NOT contain copied maintainer crate-boundary rules or manifests.
- The `cargo-generate` template under `template/` MUST NOT contain `just` modules or imported `just` files.
- The `cargo-generate` template under `template/` MUST NOT contain tooling that checks that the REST, MCP and CLI surfaces stay in step, such as snapshots of `openapi.json`, of the MCP `tools/list` result or of the clap command model, except the generated project's own `api_snapshots` test, `api_bless` example and `api-bless`/`api-check` recipes (phase-j intent A5, [ADR-RUN-0005](architecture.md) point 2).

### Rationale

If the template carried lint rules, every generated project would freeze the
rules of its birth date, and every change to the SC lint standard would need
a template change here. With sc-lint as the owner, generated projects pick up
rule changes from sc-lint and nothing in this repository changes.

### Success Criteria

1. `find template` lists none of: `clippy.toml`, `.clippy.toml`,
   `rustfmt.toml`, `.rustfmt.toml`, `deny.toml`, copied maintainer manifests,
   any `*.just` file.
2. `grep -rn "^\[lints\|^\[workspace.lints" template` prints nothing.
3. `template/sc-lint.toml` sets `minimum_version` to the version
   [REQ-RUN-0307](requirements.md) states, and
   `template/.sc-lint/bootstrap.py` exists. `template/` contains no
   placeholder `Justfile`. Recipe names are checked by REQ-RUN-0307.
4. `template/` contains no snapshot file of `openapi.json`, of MCP
   `tools/list` or of the clap command model, and no test that compares
   against one, other than the A5 files: `api/openapi.json` and
   `api/mcp-tools.json`, written by the `api_bless` example and compared by
   the `api_snapshots` test, which the `api-bless` and `api-check` recipes run.

---

## NFR-RUN-0007: rmcp is pinned to a minor version

**Status:** Active  

### Requirement Statement

Every `Cargo.toml` in this repository that names the `rmcp` crate as a
dependency MUST pin it to one minor version series. This covers the manifests
under `crates/`, the manifests under `template/` that are rendered into
generated projects, and the manifest of the throwaway spike under
`examples/spike` for as long as that directory exists.

Pinned to one minor version series means the version requirement admits
patch releases of a single `MAJOR.MINOR` only. `~3.7` and
`>=3.7.0, <3.8.0` are pinned in this sense. `"3"`, `"3.7"` (which Cargo reads
as `^3.7` and which admits 3.8) and `"*"` are not.

All manifests MUST pin the same minor version series. Sprint a-1 recorded
that series as 3.7. The only spike manifest that names `rmcp` uses `~3.7`
and resolves `rmcp` 3.7.0. a-6 and a-7 verify later manifests against 3.7.
They do not choose a second series.

Moving to a new `rmcp` minor version MUST be a deliberate change to those
manifests, validated by the template CI fixture matrix, which generates a
project per answers fixture and runs `just lint` and `just test` in it.

### Rationale

`rmcp` shipped five versions in the 30 days to 2026-09-15. A generated
project with an open-ended requirement would pick up a new minor version on
its first build and could break at random, on a day nobody changed anything.
A pin turns every upgrade into a reviewed change that CI has tested.

### Success Criteria

1. `grep -rn "rmcp" --include='Cargo.toml*' crates template examples` lists
   every manifest that names `rmcp` (a missing `examples` directory is not a
   failure). In each, the version requirement is a tilde
   requirement on `MAJOR.MINOR` or an equivalent bounded range.
2. All of those manifests show the same `MAJOR.MINOR`.
3. A pull request that changes the pinned minor version runs the template CI
   fixture matrix, and the matrix result is visible on that pull request.

---

## NFR-RUN-0008: Source file length limit (enforced by sc-lint)

**Status:** Active  

### Requirement Statement

The rule comes from the `sc-lint` package, which is the source of truth for
it; it is not stated by the sc-runtime design. This item adopts it for this
repository.

No non-test source file in this repository may exceed 1000 source lines. A
source line is a line that is neither blank (whitespace only) nor made up
only of a comment. Blank lines and comment-only lines are not counted.

The rule MUST apply at least to every `.rs` file under `crates/*/src/` and to
every `.rs` file under `template/`. Files under a `tests/` directory are test
files and are exempt.

The check MUST be the one the `sc-lint` package provides, run through
`just lint` at the repository root ([REQ-RUN-0004](requirements.md)).
`just lint` MUST fail, naming the file and its source-line count, when a file
exceeds the limit. This repository MUST NOT carry a line-counting script or
program of its own for this rule
([NFR-RUN-0004](requirements.md), [ADR-RUN-0008](architecture.md)).

The sc-lint 0.8.4 key is `[line_counts] max_production_lines = 1000` in
`sc-lint.toml`. `just lint` runs `sc-lint lint line-counts --config sc-lint.toml`.
The `template/**/*.rs` half of this limit stays with a later sprint.  
**OPEN:** whether the limit also applies to non-Rust source (for example
`scripts/new_project.py` and the wizard's HTML and JavaScript) is not
decided; it follows what the `sc-lint` rule covers.  
**OPEN:** whether a Rust file that holds only a `#[cfg(test)]` module inside
`src/` counts as a test file is not decided; it follows what the `sc-lint`
rule does.

### Rationale

The limit is a standing rule across SC projects, defined and enforced by
`sc-lint` so that every repository measures it the same way. A file with more
than 1000 lines of actual source is a module boundary that was not drawn: it
is slow to review, and agents working on it spend their context on code
unrelated to the change. Counting only source lines means documentation
comments and spacing are never a reason to split a file or to strip comments.

### Success Criteria

1. `just lint` on an unmodified checkout exits 0, and its output shows that
   the `sc-lint` source-length check ran.
2. Adding a `.rs` file with 1001 source lines under `crates/sc-config/src/`
   makes `just lint` exit non-zero with a message that names that file.
3. Adding a `.rs` file with 900 source lines plus 200 blank and comment-only
   lines (1100 physical lines) under `crates/sc-config/src/` does not make
   `just lint` fail.
4. Inspection of the root `justfile`, `scripts/` and `.github/workflows/`
   finds no line-counting command or script for this rule other than the
   call into `sc-lint`.

---

## NFR-RUN-0009: Library errors are values

**Status:** Active
**Version:** 0.9.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it).

Amended 2026-12-27 (phase-m, architect decision D28): a library crate has
at most one `sc_error::error_codes!` invocation. A crate whose errors are
another crate's codes (`monty-invoke`, `sc-runtime-db-sqlite`) declares none.

Amended 2026-12-27 (phase-m, architect decisions D10 and D20): a function
that parses the wire form may return `ErrorDocument`, a third recorded
exception below, and criterion 5 covers the sc-runtime workspace members
only; the extension modules (`sc-error-http`, `sc-error-cli`, `sc-error-py`),
including sc-error-py's `ScError` value class, are outside it.

Amended 2026-12-27 (owner, phase-m, ANC-003): a service function error that
crosses a process boundary reaches the client as an sc-error/1 document in the
envelope's `error` value, in place of the `OpError` wire form, matching
[REQ-CMD-0002](sc-command/requirements.md).

Amended 2026-12-27 (owner, phase-m, ANC-002, [ADR-RUN-0006](architecture.md)):
every sc-runtime library crate declares its error codes once with
`sc_error::error_codes!` (crate `sc-error`, ANC-004), and that generated enum
is the crate's one error enum, replacing its hand-written error type. Errors
cross crate boundaries as `sc_error::Error` through `?`, with no conversion
code between crates. The scope widens to every sc-runtime library crate
(ANC-006). The panic rule is unchanged. The phase-l error-enum table is
replaced by the error rule below; the hand-written enums it named
(`ConfigError`, `TransportError`, `RuntimeError`, `SqliteWriterError`,
`CronError`, `ScriptError`) are replaced by each crate's generated enum, and
the `sc-command` enum question is decided: `sc-command` declares its codes
like every other crate.

Amended 2026-12-23 in phase-l (ruling R10, [ADR-RUN-0034](architecture.md)):
`sc-script` joins the scope and the error-enum table with `ScriptError`, and the
obligations are restated as the labelled statements below. Version 0.2.0 is the
first numbered version of this record.

2026-10-31 bounded amendment: ADR-RUN-0017 explicitly permits the fixed
Noop fallback literal invariant under exact types 1.5.0 and the foreign
CanonicalLog::emit EventError signature. It also defines application-only
try_log unwind containment and its abort/hook limits. This is the only named
exception to the otherwise absolute banned-construct rule below.

This item is the single owner of the error rule and the panic rule for the
public API of every sc-runtime library crate: the published crates `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`,
`sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and
`sc-runtime-desktop` (ANC-006). Earlier scopes were `sc-config`,
`sc-transport`, `sc-command`, `sc-runtime`, from the 2026-10-25 amendment
`sc-runtime-db-sqlite` and `sc-cron`, and from the 2026-12-23 phase-l
amendment `sc-script`. Each crate's own non-functional requirement
references this item and adds only strictness specific to that crate. The
decision is recorded in [ADR-RUN-0006](architecture.md).

The sc-runtime design states the rule ("discriminated union; no panics") for
`sc-config` only. Extending it to `sc-transport`, `sc-command` and
`sc-runtime`, the ban on opaque error types, and the list of banned
constructs below are decided in this document; the use of `sc-error` is the
owner's decision of 2026-12-27 (ANC-002).

**Panic rule.** No public function or method may panic because of the input a
caller passes or because of the state of the environment. Environment state
includes a missing or unreadable file, malformed JSON, an unset or malformed
environment variable, an endpoint nobody is listening on, a lock already held
by another process, and a failed bind.

Code reachable from a public function MUST NOT use any of: `unwrap`,
`expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, panicking `[]`
indexing. There is no exception for a use that carries a comment saying why
it cannot fail. Test code is exempt.

**Error rule.** Every public operation of a sc-runtime library crate that
can fail MUST return `Result<T, E>`, where `E` is either the crate's
generated error enum or `sc_error::Error`. A crate's generated error enum is
the one enum its `sc_error::error_codes!` invocation declares; a crate has at
most one such invocation, and a crate whose errors are another crate's codes
has none. The crate defines no other error enum or struct. An error from another published
sc-runtime crate passes on through `?` into `sc_error::Error`, with no
`From` implementation and no `map_err` between two crates' error types.

A public API MUST NOT return an opaque error type such as `anyhow::Error` or
`Box<dyn std::error::Error>`; the error rule already excludes them, and
`sc_error::Error` is not opaque because it carries a stable code.

Recorded exception: a signature dictated by a third-party trait or macro
contract keeps the types that contract requires. There are two.
A third recorded exception is a function that parses the sc-error/1 wire
form: `sc_command::Envelope::into_result` returns `Result<T, Box<ErrorDocument>>`,
because a client cannot rebuild an `sc_error::Error` from a document
(sc-error 0.2.0 has no `Deserialize`; D10, D72,
[NFR-CMD-0012](sc-command/requirements.md)).
`sc_command::IntoMcp::into_mcp` returns
`Result<CallToolResult, McpError>`, where `McpError` is `rmcp`'s error type,
because an `rmcp` `#[tool]` function must return that type. The
`axum::response::IntoResponse` implementation for `Envelope<T>` is
infallible, because `into_response` returns a `Response`, not a `Result`.
Neither is an error the crate itself originates.

**Errors returned by a service function.** When a service function returns an
error and that error crosses a process boundary (daemon to CLI, daemon to MCP
client), it MUST reach the client as the sc-error/1 document of its
`sc_error::Error` in the `error` value of the response envelope, as
[REQ-CMD-0002](sc-command/requirements.md) defines; it is no longer an
`OpError`. The criteria for this paragraph
are those of [REQ-RUN-0203](requirements.md) (REST, MCP and CLI `--json`
return the same envelope); they are not repeated here.

Open question: whether a response the framework produces before any service
function runs is an envelope is not decided
([REQ-RUN-0203](requirements.md) owns the question). Such responses are: an
`axum` response for an unknown route, an `axum` rejection of a body that
fails to deserialise, and an `rmcp` protocol error, which reaches the MCP
client as `Err(McpError)`. Nothing in this item asserts that they are
sc-error/1 documents.

**MUST NOT statements:**

- Code reachable from a public function of a sc-runtime library crate MUST NOT use a banned panic construct.
- A sc-runtime library crate MUST NOT contain code that converts another sc-runtime library crate's error type into its own error type.

**MUST statements:**

- Every public function of a sc-runtime library crate that can fail MUST return `Result<T, E>`, where `E` is that crate's generated error enum or `sc_error::Error`.
- A service function error that crosses a process boundary MUST reach the client as an sc-error/1 document in the envelope's `error` value.

### Rationale

These crates run inside long-lived daemons and inside CLIs driven by agents.
A panic in a daemon is an outage. A panic in a CLI is a failure no agent can
parse or recover from, where a typed error with a code and hints
lets it branch. One owner for the rule keeps the crates from drifting
into different lists of banned constructs. One error type shared through
`sc-error` lets an error pass between crates through `?` without per-crate
conversion code, which was the purpose of `sc-error` (ANC-001).

### Success Criteria

1. `grep -rn "unwrap()\|\.expect(\|panic!\|unreachable!\|todo!\|unimplemented!"
   crates/*/src` prints no line outside `#[cfg(test)]` code, or each
   remaining match is shown by review to be unreachable from every public
   function. A comment on the line is not such a showing.
2. Review of `crates/*/src` finds no `[]` index expression on a slice, `Vec`,
   string or map that is reachable from a public function and can panic;
   `get` or pattern matching is used.
3. Inspection of the public API of each sc-runtime library crate: every
   fallible public function returns `Result<_, E>` with `E` equal to that
   crate's generated error enum or `sc_error::Error`, and the crate's source
   contains at most one `sc_error::error_codes!` invocation (none in
   `monty-invoke` and `sc-runtime-db-sqlite`, whose errors are another
   crate's codes).
4. Inspection of the public API of `sc-command`: the only public signatures
   that name an error type outside criterion 3 are
   `IntoMcp::into_mcp` (returning `McpError`), `Envelope::into_result`
   (returning `ErrorDocument`) and the infallible `IntoResponse`
   implementation.
5. In every sc-runtime workspace member (the extension modules
   `crates/sc-error-http`, `crates/sc-error-cli` and `crates/sc-error-py` are
   outside this criterion, D20) no public signature names `anyhow::Error` or
   `Box<dyn Error>`
   (`grep -rn "anyhow::Error\|Box<dyn .*Error" crates/*/src` prints no line
   in a `pub` signature), and no crate defines a hand-written error enum or
   struct (no `enum` or `struct` whose name ends in `Error` outside the
   `sc_error::error_codes!` invocation and test code).
6. Each crate has tests that pass bad input or a bad environment to its
   public functions (at least: missing file, malformed JSON, unreachable
   endpoint, lock already held, as applicable to the crate) and assert the
   specific `Err` variant or error code returned.
7. Each crate's non-functional requirement on errors and panics
   ([NFR-CFG-0001](sc-config/requirements.md),
   [NFR-CFG-0007](sc-config/requirements.md),
   [NFR-TRN-0004](sc-transport/requirements.md),
   [NFR-CMD-0003](sc-command/requirements.md),
   [NFR-RT-0004](sc-runtime/requirements.md)) references this item and does
   not restate a different list of banned constructs or a weaker rule.
8. Review of `crates/*/src` finds no `impl From<` and no `map_err` whose
   source type is an error type of another sc-runtime library crate.

## NFR-RUN-0101: Release benchmark thresholds

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-09
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- The release SQLite report JSON MUST show a write median of at least 140,000 row writes per second.
- The release SQLite report JSON MUST show a transaction median of at least 24,000 row writes per second.
- The release SQLite report JSON MUST show 11 measured sc-runtime write runs.
- The release SQLite report JSON MUST show 11 measured sc-runtime transaction runs.
- The release SQLite report JSON MUST show zero write errors.
- The release SQLite report JSON MUST show zero transaction errors.
- The hook benchmark MUST run the same hook through sc-cron as a monty-invoke job.
- The hook benchmark MUST run that same hook through sc-cron as a Python job.
- The hook benchmark MUST run that same hook through sc-cron as a bash job.
- The hook jobs MUST read the same input.
- The hook jobs MUST produce the same output.
- The release hook report JSON MUST show separate cold latency and warm latency measurements.
- The release hook report JSON MUST show a monty-invoke cold median of at most 0.5 ms.
- The release hook report JSON MUST show a monty-invoke warm median of at most 0.25 ms.
- The release hook report JSON MUST show a Python 3.11 cold median of at most 60 ms.
- The release hook report JSON MUST show a Python 3.11 warm median of at most 60 ms.
- The release hook report JSON MUST show a Python 3.15 cold median of at most 60 ms.
- The release hook report JSON MUST show a Python 3.15 warm median of at most 60 ms.
- The release hook report JSON MUST show a bash cold median of at most 8 ms.
- The release hook report JSON MUST show a bash warm median of at most 8 ms.

### Rationale

The configured SQLite floors for release-source measurement are 140,000 row writes per second for write and 24,000 for transaction. Each case uses 11 sc-runtime runs. The approved hook latency ceilings apply to the medians of the same Monty, Python 3.11, Python 3.15 and bash hook in cold and warm invokers. Historical measurements retain their original values.

### Success Criteria

**Acceptance Criteria:**

- [ ] At the release tag, the SQLite write benchmark has 11 sc-runtime runs, a median of at least 140,000 row writes per second and zero write errors.
- [ ] At the release tag, the SQLite transaction benchmark has 11 sc-runtime runs and a median of at least 24,000 row writes per second.
- [ ] At the release tag, the SQLite transaction benchmark records zero errors.
- [ ] The hook report shows cold and warm median and 99th percentile call latency for each of the Monty, Python 3.11, Python 3.15 and bash jobs; each median is at or below its configured ceiling.

---

## NFR-RUN-0102: Each crate stays within its approved size

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Continuous integration MUST fail if sc-lint counts more production lines for a crate than its frozen budget in [Phase H PRD section 7](plans/phase-h/sc-cron-split-prd.md#7-size-and-footprint).

**MUST NOT statements:**

- A per-crate budget change MUST NOT merge in the same pull request as code scored against that budget.
- A production-line count exclusion change MUST NOT merge in the same pull request as the code the exclusion measures.

### Rationale

Phase-h removes code overall; the budgets keep each crate at its approved size (phase-h PRD section 7).

### Success Criteria

**Acceptance Criteria:**

- [ ] A pull request one line over budget fails.
- [ ] A pull request at exactly the budget passes.

## REQ-RUN-0385: The script_endpoints template answer generates Monty and Python script endpoint examples

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The template MUST offer the answer `script_endpoints` with the default `true`.
- When `script_endpoints` is `true`, the generated project MUST contain one script endpoint example for each script kind.
- When `db` is `sqlite`, `sqlite-postgres` or `sqlite-mysql`, the Python script endpoint example MUST run SQL on `conn`, a Python `sqlite3` connection to the SQLite database.
- When `db` is not `none`, the Monty script endpoint example MUST call an app host function that reads the store.

### Rationale

The owner accepted the template answer: "10. yes" (ANC-016). Monty is the preferred kind and needs solid examples: "We will want to use monty for end user as much as possible due to performance and memory and startup times.  make sure it is a first class citizen and we have solid monty examples." (ANC-018). Every example is delivered for both kinds: "Keep Monty-Python parity in anchors" (ANC-020). A project generated with `db` set to `none` has no store, so its examples keep only the config read and the logging that REQ-RUN-0387 requires.

Amended 2026-12-23 in phase-l (architect ruling R8): the store CRUD operation and the named custom query are generated only when `db` is not `none`; the config read is generated always.

Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the statement that each example reads a config value through `ScriptHost` is dropped. sc-script has no `ScriptHost`; the example receives the application's config and logger as app objects, which REQ-SCR-0009 requires. The statement that each example calls the script store operations is replaced, because sc-script has no store operations: the Python example runs SQL on the `conn` it receives (REQ-SCR-0016), and the Monty example calls an app host function that reads the store (REQ-SCR-0015). Amended 2026-12-24 (architect ruling pyr, plan gate run-phase-l.48): the Python example's SQL is SQLite only, on a Python `sqlite3` driver connection; Postgres and MySQL read-only roles are documented, not tested (REQ-SCR-0016).

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating with default answers yields a project with a Monty script endpoint example and a Python script endpoint example.
- [ ] With a `db` that includes SQLite, the Python script endpoint example runs a SQL statement on its `sqlite3` `conn` and returns its rows; with a `db` other than `none`, the Monty script endpoint example calls an app host function that reads the store and returns its value.
- [ ] With `db` set to `none`, each script endpoint example reads a config value, makes no store call, and the generated project builds and passes its tests.

## REQ-RUN-0386: The python_wheel template answer generates a consumer pyo3 wheel crate

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The template MUST offer the answer `python_wheel` with the default `false`.
- The template MUST reject `python_wheel` set to `true` when `script_endpoints` is `false`.
- When `python_wheel` is `true`, a Python script endpoint of the generated project MUST be able to import the wheel crate after `uv sync`.

**MUST NOT statements:**

- When `python_wheel` is `false`, the generated project MUST NOT contain any file that references maturin.

### Rationale

Deferred 2026-12-24 (phase l embeds Python; the pyo3 wheel option returns in a later phase, sprint wh deferred). The owner approved both a Python helper and a consumer wheel: "we can do both in mvp if it doesn't take a lot of additional work" (ANC-010). The wheel lets Python scripts call Rust functions the consumer has ported, in line with "based on testing/requirements/performance, they will then rewrite the performance critical methods in rust." (ANC-007). It is opt-in so projects without it carry no native build dependency.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating with default answers yields no wheel crate and no file that mentions maturin.
- [ ] Generating with `script_endpoints` `false` and `python_wheel` `true` fails with an error naming `python_wheel`.
- [ ] With `python_wheel` `true`, `uv sync` in the scripts directory builds the wheel crate, and a Python script endpoint imports it and calls one of its Rust functions.

## REQ-RUN-0387: Generated script endpoint examples log through sc-observability and ship passing tests

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Each script endpoint example MUST write a log record through the logger the application passes to it.
- The generated project MUST include the script example tests for each script endpoint example.
- The script example tests MUST pass in a newly generated project.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). The owner asked for a logging example: "we already have atm and sc-compose support for monty.  make sure we have a logging example w/ sc-observability using monty." (ANC-019). Both kinds get the same aids: "Keep Monty-Python parity in anchors" (ANC-020). Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): sc-script has no log API. The application passes its own sc-observability logger to a Python example as an app object (REQ-SCR-0009) and to a Monty example as an app host function (REQ-SCR-0015), and the example logs through it. REQ-SCR-0009 covers only the Python example's objects, so this statement is kept for both kinds. The acceptance criteria drop the Rust contract test (`sc_script::testing` is withdrawn with REQ-SCR-0010) and run pytest without uv (REQ-SCR-0008).

### Success Criteria

**Acceptance Criteria:**

- [ ] Calling each script endpoint example emits a log record through the application's sc-observability logger that the application passed to it.
- [ ] The generated project contains a Monty test and a pytest test for the script endpoint examples, and no test uses `sc_script::testing`.
- [ ] `cargo test`, and pytest run without uv, pass in a project generated with default answers.

## REQ-RUN-0388: Root `Justfile` defines `lint`, `test` and `new`

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0004](requirements.md) on 2026-12-23 in phase-l (ruling
pyr B). The file is `Justfile` (capital J) at the root of the
`randlee/sc-runtime` repository, the name `sc-lint init --just` writes. The root recipe list is `lint`,
`test` and `new`.

**MUST statements:**

- The root `Justfile` MUST define every recipe of the root recipe list.
- The first line of the root `Justfile` MUST be the header that `sc-lint init --just` writes.
- `just new <dest>` MUST run `scripts/new_project.py` with `<dest>` as the destination directory.
- `just new` MUST pass every argument after `<dest>` to `scripts/new_project.py` unchanged.

### Rationale

Every SC repository exposes the same base `just` commands so that agents, CI
and people need no per-repository knowledge. Passing further arguments (for
example `--var-file <answers.json>` or `--prefill <json>`) unchanged keeps the
driver's interface the only generation interface.

### Success Criteria

1. `just --list` at the repository root shows `lint`, `test` and `new`.
2. The first line of `Justfile` is the sc-lint init header.
3. `just new <dest> --var-file wizard/fixtures/sqlite-mcp.json` invokes
   `scripts/new_project.py` with that destination and that `--var-file`
   argument (check by inspecting the recipe body).

---

## REQ-RUN-0389: Root `just lint` runs every static check

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0004](requirements.md) on 2026-12-23 in phase-l (ruling
pyr B).

`just lint` with no profile runs the sc-lint full profile through
`.sc-lint/bootstrap.py` and `sc-lint.toml`: `sc-lint lint sc-boundary` (the
`boundary` lint), line-counts, `cargo fmt --all -- --check`,
and
`cargo clippy --workspace --all-targets -- -D warnings`. `just lint gates` is the early profile of boundary plus
line-counts. The line-counts key is `[line_counts] max_production_lines`.
`template/**/*.rs` is not configured.

**MUST statements:**

- `just lint` at the repository root MUST fail when a non-test file under `crates/*/src` has more than 1000 source lines, not counting blank and comment-only lines ([NFR-RUN-0008](requirements.md)).
- `just lint` MUST exit non-zero when any check of the sc-lint full profile fails.

### Rationale

One recipe runs every static check, so a green local `just lint` predicts a
green CI lint. The `sc-lint-boundary` check that `just lint` runs is owned by
[REQ-RUN-0383](staging/REQ-RUN-0383/requirements.md) statement 1 and is not restated here.
The former `cargo clippy -p sc-cron --all-targets --features monty` step was
removed on 2026-12-23 as stale: sc-cron has no `monty` feature
([REQ-CRON-0112](sc-cron/requirements.md)). The clippy step no longer excludes sc-cron, matching the root
`sc-lint.toml` (amended 2026-12-23).

### Success Criteria

1. `just lint` exits 0 on a clean checkout of the default branch.
2. A boundary violation, a formatting error, a clippy warning, or a non-test
   file under `crates/*/src` of 1001 source lines each makes `just lint` exit
   non-zero.

---

## REQ-RUN-0390: CI lints, tests and generates only through the root recipes

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0004](requirements.md) on 2026-12-23 in phase-l (ruling
pyr B). There is exactly one recorded exception: the job required by
[REQ-RUN-0306](requirements.md), which proves that plain `cargo generate`
works without the driver, and therefore runs `cargo generate --path template ...`
and `cargo build --workspace` directly.

**MUST statements:**

- Each step in `.github/workflows/` that lints, tests or generates MUST be a `just lint`, `just test` or `just new` invocation, except the steps of the REQ-RUN-0306 job.
- A workflow under `.github/workflows/` MUST run `just lint` at the repository root on every pull request.
- A workflow under `.github/workflows/` MUST run `just test` at the repository root on every pull request.

### Rationale

Routing CI through the same recipes people run means a green local
`just lint` and `just test` predicts a green CI run; calling `cargo`,
`python` or a lint tool directly in CI would let the two drift.

### Success Criteria

1. Inspect every file in `.github/workflows/`: each lint, test or generate
   step is a `just lint`, `just test` or `just new` invocation, except the
   steps of the one plain-`cargo generate` job of
   [REQ-RUN-0306](requirements.md).
2. One workflow file under `.github/workflows/` has a `pull_request` trigger
   and steps running `just lint` and `just test` at the repository root, and
   a pull request's check list shows a run of that workflow.

---
