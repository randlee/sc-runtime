# `sc-config` Architecture

**ID Range:** ADR-CFG-0001 through ADR-CFG-0005  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Crate-level architecture and ADRs for `sc-config`. Repo-level architecture is in
[`../architecture.md`](../architecture.md); this crate's requirements are in
[`requirements.md`](requirements.md); its boundary manifest is
`boundaries/sc-config/`. ADRs follow
the shared SC requirement and ADR templates. Only ADRs with **Status: Active**
are binding; an Active ADR changes only through a later ADR that names it. An
ADR with **Status: Proposed** binds nothing, is not cited as governing by any
sprint plan, and is not enforced by `arch-qa` until a later change makes it
Active.

## Role

A leaf crate. It reads files and an environment source and returns the caller's
type, or a typed error. It knows nothing about daemons, transport, envelopes or
observability, and nothing in this workspace is a dependency of it.

## Public surface

| Item | Purpose |
|---|---|
| `AppName` | validated configuration identity; `new` / `TryFrom<&str>` rejects with `APP.INVALID_NAME`. `env_prefix` upper-cases ASCII letters and maps both `-` and `_` to `_`, then appends `__`, so `my-app` and `my_app` share `MY_APP__` |
| `load::<T>(app: AppName) -> Result<T, ConfigError>` | convenience: `./config` and the process environment |
| `Loader::new(app, config_dir, environment) -> Loader` | stores an `AppName`, a `PathBuf`, and `Vec<(OsString, OsString)>` |
| `Loader::load::<T>() -> Result<T, ConfigError>` | same merge as `load`, using only those inputs |
| `ConfigError` | typed error enum; inventory below and [REQ-CFG-0004](requirements.md) |

Added by [ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names)
and [ADR-CFG-0005](#adr-cfg-0005-products-use-one-standard-layer-order): `Layers`, `Resolved`, the `LayerSource` trait and `Layer`;
`FileSource`, `EnvSource`, `ValueSource`; `Source`, `SourceKind`,
`ResolvedRow`; `StandardLayers`, `StandardContext`, `Slot`. `ConfigError`
is `#[non_exhaustive]` and also has `UnknownKey`, `SourceFailed`,
`AmbiguousFile` and `UnsupportedFormat` ([REQ-CFG-0009](requirements.md)).

## How loading works

This is `Loader`'s behaviour. Its rules are owned by
[REQ-CFG-0001](requirements.md) (files and `merge`) and
[REQ-CFG-0002](requirements.md) (environment); the steps below summarise
them. The same steps run as `Loader`'s preset stack on the layered engine
([ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names),
[REQ-CFG-0008](requirements.md)).

1. Read `default.json` into a `serde_json::Value` (required).
2. Read `local.json` if present and merge it over the first value.
3. Keep environment entries whose encoded name starts with
   `AppName::env_prefix`. That prefix upper-cases ASCII letters and maps
   both `-` and `_` to `_`. Apply matching entries in ascending encoded-byte
   order of the variable name. Split the
   rest on `__` into a key path, parse the value as JSON or fall back to a
   string, and set it at that path. A longer name that extends a shorter one
   wins. An empty segment, or a path through a non-object, is
   `CFG.OVERRIDE`. A prefix match that is not Unicode is `CFG.NON_UNICODE`.
4. Deserialise the merged value into `T` once.

---

## ADR-CFG-0001: `sc-config` returns `ConfigError` values and never panics

**Status:** Active  
**Version:** 1.1.0
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19; applies the repository rule that library errors are typed values ([ADR-RUN-0006](../architecture.md)); the `ConfigError` variant set is decided in this document  

Amended by: [ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names) item 5 amends items 3 and 4 and adds the inventory rows marked ADR-CFG-0004 below.

Amended 2026-12-10 (owner ruling, GitHub #419; architect ruling on the variant): one variant, `Write { path, message }` with code `CFG.WRITE`, covers every failure of `write_file`, and the inventory gains its row.

### Context

`sc-config` (`crates/sc-config`) is the standalone configuration crate: it
reads JSON files, applies environment-variable overrides, and deserialises the
result into the caller's serde type. A program calls it first in `main`,
before logging or any other error reporting is initialised. Its failures are
user mistakes, such as a typo in a JSON file or a missing file, far more often
than bugs. A panic at that point prints a Rust backtrace that tells the user
nothing about which file to fix, and an agent driving the program cannot parse
it. The design states that every `sc-config` method returns a discriminated
union, in Rust an enum such as `Result<T, ConfigError>` with a typed error
enum, and that there are no panics. The design also limits the crate's
dependencies to `serde` and `serde_json`, which rules out error-helper crates.

### Decision

1. Every public function and method of `sc-config` that can fail returns
   `Result<T, ConfigError>`.
2. `ConfigError` is one public enum, written by hand in `crates/sc-config`.
   It implements `std::fmt::Debug`, `std::fmt::Display` and
   `std::error::Error` without a derive macro from another crate.
3. Decided in this document: `ConfigError` has a distinct variant for each
   of: `default.json` missing; a
   file that exists but cannot be read; a file whose content breaks the rules
   of its format; an
   environment override whose key path passes through a non-object value; the
   merged document failing to deserialise into the caller's type.
4. Each variant carries, as typed fields, the file path or the environment
   variable name at fault ([REQ-CFG-0004](requirements.md)).
5. No code reachable from the public API panics. The repository rule
   ([NFR-RUN-0009](../requirements.md)) applies with no commented-exception
   allowance: no `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`,
   `unimplemented!`, or panicking `[]` indexing, reachable from a public
   function.
6. Stricter than the repository rule, decided in this document: `sc-config`
   also bans `assert!`, `assert_eq!` and `assert_ne!` in code reachable from a
   public function, and non-test code reads the process environment with
   `std::env::vars_os`, not `std::env::vars`, which panics on a variable that
   is not valid Unicode.
7. `thiserror` and `anyhow` are not dependencies of `sc-config`.
8. `Loader::new` only stores a validated `AppName`, a directory, and the
   caller's environment pairs, so it returns `Loader`. `AppName::new` can
   fail and returns `Result<AppName, ConfigError>`. Only operations that can
   fail return `Result` ([NFR-CFG-0001](requirements.md)).
9. `sc_config::AppName` uses the shared predicate: ASCII `A-Z`, `a-z`, `0-9`,
   `-`, and `_`, length 1 through 64 bytes. Display is `as_str` or
   `AsRef<str>`. The type does not implement `Deref`. Invalid names are
   `APP.INVALID_NAME`.

Error inventory. One row per `ConfigError` variant. The cause payload is the
variant's typed fields. Path, line, and column stay on the variants that
carry a source location.

| Failure mode | Stable code | Cause payload | Recovery steps |
|---|---|---|---|
| Application name rejected at construction | `APP.INVALID_NAME` | `InvalidName.name`, the rejected string | Use 1 to 64 bytes of ASCII letters, digits, `-`, and `_`. |
| `default.json` is absent | `CFG.MISSING_DEFAULT` | `MissingDefault.path`, the full path looked up | Create that file and load again. |
| A present file cannot be read | `CFG.READ` | `Read.path` and `Read.source` (`std::io::Error`) | Make the file readable, or replace a directory at that path with a file. |
| File content breaks the rules of its format (JSON, or YAML or TOML under [REQ-CFG-0012](requirements.md)), including non-UTF-8 | `CFG.PARSE` | `Parse.path`, `Parse.line`, `Parse.column`, and `Parse.message` | Fix the file at that line and column; the message names the rule. The file must be UTF-8. |
| Two or more files for one stem in one folder | `CFG.AMBIGUOUS_FILE` | `AmbiguousFile.paths`, every path found | Keep one file per stem and delete or rename the others. |
| A `.yaml`, `.yml` or `.toml` file whose feature is not enabled ([REQ-CFG-0011](requirements.md) item 3) | `CFG.UNSUPPORTED_FORMAT` | `UnsupportedFormat.path`, `.extension`, `.feature` | Enable the named feature, or use a `.json` file. |
| Override path is empty or walks through a non-object | `CFG.OVERRIDE` | `Override.variable`, the full variable name | Drop the empty segment, or change the name so the path does not descend through a scalar, array, or null. |
| Merged document does not match `T` | `CFG.DESERIALIZE` | `Deserialize.message`, `Deserialize.files`, and `Deserialize.variables` | Align the merged JSON with `T`. The listed files and variables are the inputs that were applied. |
| Prefix-matching environment entry is not Unicode | `CFG.NON_UNICODE` | `NonUnicode.variable`, the name as `OsString` | Use a Unicode name and value. Names that do not start with the prefix are ignored. |
| (ADR-CFG-0004) A file holds a key outside its accepted set | `CFG.UNKNOWN_KEY` | `UnknownKey.path`, `UnknownKey.key` | Remove the key from that file, or set it where it is accepted. |
| (ADR-CFG-0004) A consumer-defined source failed | `CFG.SOURCE` | `SourceFailed.origin`, `SourceFailed.message` | Follow the message from that source. |
| (Amended 2026-12-10) `write_file` failed: a value the target format cannot represent, or an I/O failure while writing or renaming ([REQ-CFG-0016](requirements.md), [REQ-CFG-0018](requirements.md)) | `CFG.WRITE` | `Write.path`, `Write.message` | For a TOML path, remove null values and pass an object as the root; otherwise make the directory writable and write again. The original file is unchanged. |

### Rationale

`sc-config` runs before logging exists and its failures are usually user
mistakes, so each failure must reach the caller as a typed value naming the
file or variable to fix. A panic or an opaque error would leave both a user
and an agent without that information. Writing the enum by hand keeps the
dependency list to `serde` and `serde_json`.

### Consequences

- The `main.rs` of a generated project matches on the result of
  `sc_config::load(AppName::new("my-app")?)`, prints the error, and returns an exit code. It
  needs no panic handler.
- Callers can branch on the variant, for example to treat a missing
  `default.json` differently from a malformed one.
- The hand-written `Display` and `Error` implementations cost a few dozen
  lines. That cost is what keeps `thiserror` out of the dependency list.
- Adding a failure mode later means adding a variant, which is a breaking
  change for callers that match exhaustively.

### Alternatives Considered

- `thiserror` to derive `Display` and `Error`. Rejected: it adds a third
  dependency and a proc-macro compile step to save a few dozen lines for one
  enum.
- `anyhow::Error` as the public error type. Rejected: it is opaque, so a
  caller cannot branch on the failure or read the file path as data, and it is
  also an extra dependency.
- Panicking on a missing `default.json`, on the grounds that the program
  cannot continue anyway. Rejected: whether to continue is the caller's
  decision, and a panic before logging exists is the least diagnosable failure
  a program can have.

### Implementation

Enforced by: the `req-qa` review agent (`.claude/agents/req-qa.md`)
checking code changes against [NFR-CFG-0001](requirements.md), which holds the
grep patterns and malformed-input tests; the `rust-best-practices-agent`
review agent (`.claude/agents/rust-best-practices-agent.md`) checking for
panicking constructs and opaque error types in the public API.

### Related Documents

- [NFR-CFG-0001](requirements.md): public API returns
  `Result<T, ConfigError>`; no panics
- [REQ-CFG-0004](requirements.md): the `ConfigError` variants and the data
  each carries
- [ADR-RUN-0006](../architecture.md): the repository-wide rule that public
  library APIs return typed errors and do not panic
- [NFR-RUN-0009](../requirements.md): owner of the list of banned panicking
  constructs for the four library crates

---

## ADR-CFG-0002: Merge layers as `serde_json::Value`, deserialise once

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19 (JSON files with environment overrides); merge strategy and environment-variable naming scheme decided in this document  

Amended by: [ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names) item 5 amends the Context and item 3. The other items stay binding, and the Enforced-by check of one `serde_json::from_value::<T>` call applies to the single call in `Resolved::deserialize`.

### Context

`sc-config` (`crates/sc-config`) builds one configuration from three layers,
lowest precedence first: `config/default.json` (checked in),
`config/local.json` (gitignored, optional), and environment variables. The
result must be the caller's own serde type, for example a generated project's
`AppConfig` struct. The design fixes the layers and the JSON format. It does
not say how layers are combined, and it states no naming scheme for the
environment variables. The naming scheme `<APP>__<KEY>__<KEY>` is decided in
this document ([REQ-CFG-0002](requirements.md)).

Layering can be done in two places. It can be done on typed structs: each
layer is deserialised into a "partial" version of the caller's type in which
every field is `Option`, and the partials are merged field by field. Or it can
be done on untyped JSON before any typed deserialisation happens. The typed
route forces every project to write and maintain a second, parallel struct for
each config struct, or forces this crate to ship a derive macro to generate
one.

### Decision

1. Each file is parsed into a `serde_json::Value`.
2. The `local.json` value is merged over the `default.json` value as untyped
   JSON: two objects merge key by key, recursively; in every other case the
   upper layer's value replaces the lower layer's value, arrays and `null`
   included ([REQ-CFG-0001](requirements.md)).
3. Each environment override is applied to the same `serde_json::Value`: the
   variable name gives a key path, the variable's value is parsed as JSON or
   else taken as a string, and it is set at that path
   ([REQ-CFG-0002](requirements.md)).
4. The final `serde_json::Value` is deserialised into the caller's
   `T: serde::de::DeserializeOwned` exactly once, with
   `serde_json::from_value`. No layer is deserialised into `T` on its own.
5. `sc-config` defines no schema, no partial-struct trait and no derive macro.
6. JSON is always available. YAML and TOML are parsed only when the optional
   features `yaml` and `toml` are enabled
   ([REQ-CFG-0011](requirements.md), [REQ-CFG-0012](requirements.md)). Every
   format is converted to one `serde_json::Value` before merging, so items 1
   to 5 apply to every format unchanged. Each format is one module that
   turns file text into a `serde_json::Value` or a `Parse` error, so adding
   a format changes no merge code.
7. YAML text is read from the `serde-saphyr` event parser, and this crate
   types the scalars (owner decision, 2026-11-29). The library's own typed
   deserialiser turns an integer outside `i64` and `u64`, and an integer
   with a leading zero, into a float, which REQ-CFG-0012 forbids. The
   library is still used for parsing and for its budget.

### Consequences

- A project's config type is one ordinary `#[derive(Deserialize)]` struct.
  Its serde attributes, `#[serde(default)]` values and any validation in its
  `Deserialize` implementation govern the result.
- `local.json` and the environment may hold any subset of keys, because no
  layer has to be a complete `T`.
- A type error surfaces once, at the end, against the merged document. The
  value's origin is no longer known at that point, so the error cannot name
  the one file at fault. The deserialisation variant of `ConfigError`
  therefore carries the list of files that were read and the names of the
  environment variables that were applied
  ([REQ-CFG-0004](requirements.md)).
- Syntax errors are still attributed exactly, because each file is parsed on
  its own before merging.
- The whole configuration is held in memory as a `serde_json::Value` during
  the load. Config files are small, so this is acceptable.

### Alternatives Considered

- Partial-struct merging: deserialise each layer into an all-`Option` copy of
  the caller's type and merge field by field. Rejected: every project would
  maintain a parallel struct per config struct, or this crate would need a
  proc-macro, which breaks the dependency limit
  ([NFR-CFG-0002](requirements.md)).
- A bespoke configuration language with its own layering syntax. Rejected: it
  is more code and a new format for users to learn, where JSON plus a merge
  function does the job.
- YAML and TOML parsers always compiled in. Rejected: a default build would
  then depend on more than `serde` and `serde_json`
  ([NFR-CFG-0002](requirements.md)).
- A separate format crate. Rejected: the owner decision of 2026-11-28 chose
  optional features on `sc-config` over a separate crate.

### Implementation

Enforced by: the `arch-qa` review agent (`.claude/agents/arch-qa.md`),
which checks every plan and code change touching `crates/sc-config` against
this decision: one `serde_json::from_value::<T>` call on the merged value, no
per-layer typed deserialisation, no partial-struct trait or macro, no parser
other than `serde_json`, `serde-saphyr` behind feature `yaml` and `toml`
behind feature `toml`, and no format-specific code in the merge. The merge
and override unit tests required by [REQ-CFG-0001](requirements.md) and
[REQ-CFG-0002](requirements.md), and the format tests required by
[REQ-CFG-0011](requirements.md) and [REQ-CFG-0012](requirements.md), check
the behaviour.

### Related Documents

- [REQ-CFG-0001](requirements.md): file layers and the `merge` rules
- [REQ-CFG-0002](requirements.md): environment-variable naming, value parsing
  and path rules
- [REQ-CFG-0004](requirements.md): the deserialisation error lists the
  contributing files and variables
- [REQ-CFG-0011](requirements.md), [REQ-CFG-0012](requirements.md): the
  YAML and TOML formats and their content rules

---

## ADR-CFG-0003: `sc-config` is synchronous; two dependencies plus two optional format crates

**Status:** Active  
**Version:** 1.1.0
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19 (dependency list; reload, notification and async deferred)  

### Context

`sc-config` (`crates/sc-config`) is linked into every daemon and every CLI
built on this repository, and is meant to be usable by any Rust program on its
own. It is the first call in `main`. Automatic reloading, change notification
and async interop are wanted eventually. Building them now would bring an
async runtime (`tokio`) and a file watcher into every program that only reads
its configuration once at start-up, including small CLIs where compile time
and binary size matter. The design lists the crate's dependencies as `serde`
and `serde_json`, states that `sc-observability` and its OTel export crate
(`sc-observability-otlp`) stay independent of `sc-config`, and records the
reload features as a note for later, possibly as a separate
`sc-config-tokio` crate. The owner decided on 2026-11-28 that YAML and TOML
go behind optional features on `sc-config` itself, chosen over a separate
crate.

### Decision

1. The `[dependencies]` table of `crates/sc-config/Cargo.toml` holds `serde`
   and `serde_json`, plus optional `serde-saphyr` (feature `yaml`) and
   `toml` (feature `toml`), as [NFR-CFG-0002](requirements.md) and
   [NFR-CFG-0006](requirements.md) state. It
   holds no other dependency.

   Amended 2026-12-10 (owner ruling, GitHub #419): for `write_file`
   ([REQ-CFG-0013](requirements.md) through
   [REQ-CFG-0016](requirements.md) and [REQ-CFG-0018](requirements.md)), `serde-saphyr` is built with its
   `serialize` feature as well as `deserialize`, and `serde_json` is built
   with its `preserve_order` feature. `toml` is built with its
   `preserve_order` feature too, since its tables are sorted otherwise
   (architect ruling, 2026-12-10). Each `preserve_order` adds `indexmap` as
   a transitive dependency only; the table gains no direct dependency.
2. `sc-config` does not depend on `tokio`, on `sc-observability`, on
   `sc-observability-otlp`, or on any other crate of this workspace
   (`sc-transport`, `sc-command`, `sc-runtime`).
3. The public API is synchronous: no `async fn`, no returned `Future`, no
   spawned thread or task.
4. `sc-config` does not watch files, reload, or notify callers of changes.
5. If reload, change notification or async interop is built later, it goes
   into a separate crate, possibly named `sc-config-tokio`, that depends on
   `sc-config`. `sc-config` never depends on that crate, and these features
   are not added to `sc-config` behind a Cargo feature. The format features
   add parsing code only: no runtime, thread, task or I/O beyond the file
   read that already happens.
6. In `boundaries/sc-config/sc-config.toml`, `allowed_dependents` is
   `sc-config-py` only ([REQ-RUN-0005](../requirements.md)), and
   `allowed_dependencies` is `serde`, `serde_json`,
   `serde-saphyr` and `toml`. Its
   `forbidden_edges` and the forbidden-name policy are owned by that manifest
   and [REQ-RUN-0005](../requirements.md); `cargo tree -p sc-config -e normal --prefix none`
   fails the crates.io names in that policy. `[public] facade` lists every
   `lib.rs` export, checked by the shared test
   `tests/unit/boundaries/test_facade_matches_pub_use.py` (sc-lint test step
   `boundary-facades`), because `sc-lint` does not compare
   the facade with the crate. Process tests re-execute the integration-test
   binary with the exact `child_entry` test in `tests/process.rs`; no
   `src/bin/` helper is built or published, and the helper is not a facade item.

### Consequences

- A CLI built without the format features pays nothing for configuration
  beyond `serde` and `serde_json`, which it already links for its request
  and response types.
- Feature unification turns a parser on for every `sc-config` user in a
  build that enables it. This is accepted because a parser brings no runtime
  and no forbidden crate ([NFR-CFG-0005](requirements.md) `cargo tree`
  criterion, run with `--all-features`).
- `load` can be called before an async runtime exists and from inside an
  async `main` alike. A load is a few small file reads, so blocking briefly at
  start-up is acceptable.
- Logging configuration can be read before logging is initialised, because
  this crate does not depend on `sc-observability`. The program passes the
  loaded values to `sc-observability` itself.
- Adding reload later is an additive new crate, not a breaking change to this
  one.
- A program that wants live reload in v0.1 must call `load` again itself.
- Amended 2026-12-10: `write_file` keeps key order and can write YAML,
  at the cost of `indexmap` in every build of `sc-config` and the
  `serialize` code of `serde-saphyr` in builds with `yaml`.

### Rationale

A configuration crate that every program calls first must not bring a
runtime, a watcher or a logging stack into programs that read their
configuration once. Keeping reload in a later separate crate keeps this
crate small and makes reload an additive change. The format crates add
parsing code only, so they may sit behind features on this crate.

### Alternatives Considered

- Async and reload support inside `sc-config` behind a Cargo feature.
  Rejected: cargo unifies the features of a crate across all packages built
  in one invocation, so under `cargo build --workspace` one crate enabling
  the feature would pull `tokio` into every other user of `sc-config` in that
  build, the CLI included; it also doubles the API surface to test. The same
  unification applies to the `server` feature of `sc-transport` and
  `sc-command`. Whether workspace-wide builds are exempt from the rule that a
  CLI links no server-side dependency, or those crates must be split into
  client and server crates instead, is recorded as **OPEN** in
  [NFR-RUN-0001](../requirements.md) and
  [ADR-RUN-0003](../architecture.md), to be measured by the spike. This ADR
  does not depend on the outcome: `sc-config` never puts reload,
  notification or async behind a feature. Its two format features, `yaml`
  and `toml`, add parsing code only.

### Implementation

Enforced by: `boundaries/sc-config/sc-config.toml`, checked by
`sc-lint lint sc-boundary`, whose `forbidden_edges` lists the workspace
crates `sc-config` must not depend on. [REQ-RUN-0005](../requirements.md)
owns the full forbidden-name policy.
The `Cargo.toml` inspections in [NFR-CFG-0002](requirements.md),
[NFR-CFG-0004](requirements.md) and [NFR-CFG-0006](requirements.md), and
the `cargo tree -p sc-config -e normal --prefix none` check of
[NFR-CFG-0005](requirements.md), run without and with `--all-features`, fail a line beginning with a forbidden crate name followed
by a space, including `sc-observability-types`. The `async fn` and `.await`
grep in [NFR-CFG-0003](requirements.md) covers the synchronous rule.

### Related Documents

- [NFR-CFG-0002](requirements.md): dependencies are `serde` and
  `serde_json`, plus two optional format crates
- [NFR-CFG-0003](requirements.md): synchronous API in v0.1; reload,
  notification and async out of scope
- [ADR-RUN-0007](../architecture.md): the repository is async end to end on
  Tokio, and records `sc-config` as the synchronous exception
- [REQ-RUN-0005](../requirements.md): owner of the workspace-internal edges
  and forbidden edges of all four crates
- [NFR-RUN-0001](../requirements.md) and [ADR-RUN-0003](../architecture.md):
  hold the OPEN on cargo feature unification under `cargo build --workspace`

---

## ADR-CFG-0004: One layered engine; consumers extend it with sources and names

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-11-22  
Source: extensibility review of PR #153 (`sc-config` `layers`, sc-agent team), 2026-11-22; owner rulings of 2026-11-22 (extension points are a trait and consumer-given names; no options beyond those). Amends [ADR-CFG-0002](architecture.md) Context and item 3, and [ADR-CFG-0001](architecture.md) items 3 and 4 and its inventory, as stated in Decision item 5  

### Context

ADR-CFG-0002 fixed three layers: `default.json`, `local.json` and the
environment. sc-agent needs more: flags above the environment, several
files, aliased variables, per-file key sets and per-leaf provenance. PR #153
met that with a second loader that had a closed source enum, a fixed
precedence, a separate error type without codes and a per-layer decode into
`T`, which ADR-CFG-0002 item 4 forbids.

### Decision

1. `sc-config` has one layered engine: `Layers` over an ordered list of
   `LayerSource`s ([REQ-CFG-0005](requirements.md)). `Loader` and
   `StandardLayers` are stacks on it.
2. Consumers extend `sc-config` in two ways only: by implementing the
   public `LayerSource` trait, and by passing their own names (family,
   products, env prefix, aliases) when they build a stack. The built-in
   sources have only the options their consumers use (`optional`,
   `accepts`, `alias`): no format hook beyond the built-in `yaml` and
   `toml` features ([REQ-CFG-0011](requirements.md)), no size cap, no
   environment naming options ([REQ-CFG-0006](requirements.md)).
3. Layers fold as `serde_json::Value` with the one `merge`, and the result
   is deserialised into `T` once. An environment value and a file value for
   the same setting therefore reach `T` the same way.
4. `sc-config` never parses command lines; flags enter as a `ValueSource`.
   It stays synchronous ([NFR-CFG-0003](requirements.md)).
5. This ADR amends ADR-CFG-0002 and ADR-CFG-0001 as follows:
   - ADR-CFG-0002 Context: the layers are caller-defined; the three-layer
     stack is `Loader`'s ([REQ-CFG-0008](requirements.md)).
   - ADR-CFG-0002 item 3: `EnvSource` applies the same override rules as
     a layer over the value below it. The result is identical.
   - ADR-CFG-0001 items 3 and 4 and inventory: `ConfigError` becomes
     `#[non_exhaustive]` and gains the variants of
     [REQ-CFG-0019](requirements.md) (split from REQ-CFG-0009, 2026-12-10); item 4 reads "the path, variable or
     source at fault". Item 3 and the `CFG.MISSING_DEFAULT` row read "a
     required file is absent" in place of "`default.json` is absent".
6. New public enums, and new public structs with public fields, are
   `#[non_exhaustive]`, so a later field or variant does not break callers.

### Consequences

- sc-agent builds its stack with `StandardLayers`
  ([ADR-CFG-0005](architecture.md)); PR #153 is reworked onto this design.
  sc-agent 0.3.x keeps building from tag `sc-config-pin-0.3` until a
  release carries it.
- Callers that match `ConfigError` exhaustively add a wildcard arm. Variant
  literals still compile. One minor-version bump of the pre-1.0 crate.
- A type error is still reported against the merged value. `resolve()`
  then `rows()` shows which source set the failing key.

### Alternatives Considered

- Merge PR #153 and generalise later. Rejected: its public types are
  exhaustive, so each later change breaks callers.
- Options on the built-in sources (formats beyond the `yaml` and `toml`
  features, size cap, env separator and key case). Rejected: no consumer
  needs them, and each one is
  specification, code and error handling. A consumer that does need one
  writes a `LayerSource`.
- Per-layer typed validation. Rejected by ADR-CFG-0002 item 4; provenance
  attributes errors instead.

### Implementation

Enforced by: the success criteria of
[REQ-CFG-0005](requirements.md) through [REQ-CFG-0009](requirements.md), run
by `cargo test -p sc-config`, and
`arch-qa` review for a second load pipeline, a second error type, or a
new public enum or field-bearing struct without `#[non_exhaustive]`.

### Related Documents

- [ADR-CFG-0001](architecture.md), [ADR-CFG-0002](architecture.md):
  amended by item 5
- [ADR-CFG-0005](architecture.md): the standard stack built on this engine
- [REQ-CFG-0005](requirements.md) through [REQ-CFG-0009](requirements.md)

---

## ADR-CFG-0005: Products use one standard layer order

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-11-22  
Source: owner instruction, 2026-11-22 ("define a recommended order and methods that enforce that order ... if teams pick and choose, all products will work differently"); owner rulings of 2026-11-22 on folders (`~/.<family>/<product>`) and names; owner ruling of 2026-11-28 (no per-tool sub-folder: a tool is a product); owner direction relayed by ai-lead@sc-ai  

### Context

With only `Layers`, each product would choose its own precedence and its
own paths, and products built on `sc-config` would behave differently.
sc-agent ships several products (CLIs and wheels) that share one folder,
`~/.sc-agent/`, each with its own file.

### Decision

1. The standard order has seven slots, lowest first: defaults, system,
   user, project, local, environment, flags
   ([REQ-CFG-0010](requirements.md)). A project's settings override a
   user's, as in git's system, global, local order.
2. `StandardLayers` enforces it. Consumers choose which slots to fill and
   may insert their own source above a named slot; they cannot reorder
   slots.
3. The family names the folder and each product names its files:
   `~/.<family>/<product>.<ext>` and
   `<project_root>/.<family>/<product>.<ext>`, each overridden by
   `<product>.local.<ext>` in the same folder. `<ext>` is the enabled
   extension found for that stem ([REQ-CFG-0011](requirements.md) item 5).
   There is no per-tool sub-folder: a tool is a product.
4. The consumer passes the home override, system folder and project root.
   `sc-config` derives only the user folder: a consumer-nameable
   `<FAMILY>_HOME` variable relocates it (so several apps and instances
   can share one environment), else `~/.<family>/` from `HOME`, or
   `USERPROFILE` on Windows, in the environment it is given.
5. Products built on `sc-config` use `StandardLayers`. A product that uses
   raw `Layers` says why in its own architecture document. `load` and
   `Loader` remain for the template's `config/` layout
   ([REQ-CFG-0008](requirements.md)).

### Consequences

- Every product's configuration is found in the same places and overrides
  in the same order.
- sc-agent fills defaults, user, local, env (prefix plus aliases such as
  `SC_PROJECT`) and flags, with products `[sc-agent, decidr]`.
- The system folder has no built-in location. The crate README and the
  rustdoc of `with_system_dir` recommend `/etc/<family>/` on Unix and
  `%ProgramData%\<family>\` on Windows.

### Alternatives Considered

- A recommended order without enforcement. Rejected: teams then pick and
  choose.
- XDG or `%APPDATA%` user folders. Rejected: one folder,
  `~/.<family>/`, is simpler and is what sc-agent uses.
- Detecting the project root by walking up to `.git`. Rejected: the
  consumer knows its root and passes it.

### Implementation

Enforced by: the success criteria of [REQ-CFG-0010](requirements.md),
run by `cargo test -p sc-config`, and `arch-qa` review for a product using
raw `Layers` without a stated reason.

### Related Documents

- [ADR-CFG-0004](architecture.md): the engine and extension points
- [REQ-CFG-0010](requirements.md)
