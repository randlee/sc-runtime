# Architecture Decision: `sc-config` returns `ConfigError` values and never panics

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## ADR-CFG-0001: `sc-config` returns `ConfigError` values and never panics

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

`sc-config` (`crates/sc-config`) is the standalone configuration crate: it
reads JSON files, applies environment-variable overrides, and deserialises the
result into the caller's serde type. The design states that every `sc-config` method returns a discriminated
union, in Rust an enum such as `Result<T, ConfigError>` with a typed error
enum, and that there are no panics. The design also limits the crate's
dependencies to `serde` and `serde_json`, which rules out error-helper crates.

The problem is that a program calls `sc-config` first in `main`, before
logging or any other error reporting is initialised, so a panic there
prints a Rust backtrace that tells the user nothing about which file to
fix and that an agent driving the program cannot parse.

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
   variable name at fault ([REQ-CFG-0004](../requirements/REQ-CFG-0004.md)).
5. No code reachable from the public API panics. The repository rule
   ([NFR-RUN-0009](../../requirements.md)) applies with no commented-exception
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
   fail return `Result` ([NFR-CFG-0001](../requirements/NFR-CFG-0001.md)).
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
| File content breaks the rules of its format (JSON, or YAML or TOML under [REQ-CFG-0012](../requirements/REQ-CFG-0012.md)), including non-UTF-8 | `CFG.PARSE` | `Parse.path`, `Parse.line`, `Parse.column`, and `Parse.message` | Fix the file at that line and column; the message names the rule. The file must be UTF-8. |
| Two or more files for one stem in one folder | `CFG.AMBIGUOUS_FILE` | `AmbiguousFile.paths`, every path found | Keep one file per stem and delete or rename the others. |
| A `.yaml`, `.yml` or `.toml` file whose feature is not enabled (the feature-not-enabled rule of [REQ-CFG-0011](../requirements/REQ-CFG-0011.md)) | `CFG.UNSUPPORTED_FORMAT` | `UnsupportedFormat.path`, `.extension`, `.feature` | Enable the named feature, or use a `.json` file. |
| Override path is empty or walks through a non-object | `CFG.OVERRIDE` | `Override.variable`, the full variable name | Drop the empty segment, or change the name so the path does not descend through a scalar, array, or null. |
| Merged document does not match `T` | `CFG.DESERIALIZE` | `Deserialize.message`, `Deserialize.files`, and `Deserialize.variables` | Align the merged JSON with `T`. The listed files and variables are the inputs that were applied. |
| Prefix-matching environment entry is not Unicode | `CFG.NON_UNICODE` | `NonUnicode.variable`, the name as `OsString` | Use a Unicode name and value. Names that do not start with the prefix are ignored. |
| (ADR-CFG-0004) A file holds a key outside its accepted set | `CFG.UNKNOWN_KEY` | `UnknownKey.path`, `UnknownKey.key` | Remove the key from that file, or set it where it is accepted. |
| (ADR-CFG-0004) A consumer-defined source failed | `CFG.SOURCE` | `SourceFailed.origin`, `SourceFailed.message` | Follow the message from that source. |

### Rationale

A program calls it first in `main`,
before logging or any other error reporting is initialised. Its failures are
user mistakes, such as a typo in a JSON file or a missing file, far more often
than bugs. A panic at that point prints a Rust backtrace that tells the user
nothing about which file to fix, and an agent driving the program cannot parse
it.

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
checking code changes against [NFR-CFG-0001](../requirements/NFR-CFG-0001.md), which holds the
grep patterns and malformed-input tests; the `rust-best-practices-agent`
review agent (`.claude/agents/rust-best-practices-agent.md`) checking for
panicking constructs and opaque error types in the public API.

### Related Documents

Source: sc-runtime design, 2026-09-19; applies the repository rule that library errors are typed values ([ADR-RUN-0006](../../architecture.md)); the `ConfigError` variant set is decided in this document

Amended by: [ADR-CFG-0004](ADR-CFG-0004.md), in its amendment decision, amends the variant-set decision and the typed-fields decision of this record and adds the inventory rows marked ADR-CFG-0004 above.

- [NFR-CFG-0001](../requirements/NFR-CFG-0001.md): public API returns
  `Result<T, ConfigError>`; no panics
- [REQ-CFG-0004](../requirements/REQ-CFG-0004.md): the `ConfigError` variants and the data
  each carries
- [ADR-RUN-0006](../../architecture.md): the repository-wide rule that public
  library APIs return typed errors and do not panic
- [NFR-RUN-0009](../../requirements.md): owner of the list of banned panicking
  constructs for the four library crates
