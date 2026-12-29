# Phase M, wave 1 design

Status: draft for the wave-1 cut. Inputs: `intent.md`, `anchors.md`,
`decisions.md` (D1-D41), `plan.toml`, the records each track lists, the code at
`origin/develop`, and the published `sc-error` 0.2.0 / `sc-error-macros` 0.2.0
source. Every API below is the real 0.2.0 API; nothing assumes a newer release.

Conventions in this document:

- `[REQ-...]` after an item names the records it satisfies; `Dn` names a decision.
- **OPEN:** marks a choice no record or decision settles, with the recommended
  choice. Developers implement the recommendation unless the architect rules
  otherwise on the decision bead.
- **Prototype:** marks an item whose API use is not yet proven by any code in the
  repo; the developer proves it first in a test in the same bead. Everything not
  marked is straightforward.

## 0. Facts about sc-error 0.2.0 that every track relies on

These are read from the published source, not assumed.

- `sc_error::error_codes!` expands to bare items at its call site: one
  `pub const NAME: Code` per row, one `pub const CLASS: Class` per class,
  `ALL: &[Code]`, `CLASSES: &[Class]`, `CATALOG: Catalog`, one constructor
  `fn name(..) -> Error` per row, and, with `pub enum Name`, a generated enum.
  Every crate calls it once (D28), in `src/codes.rs`, declared `pub mod codes;`
  in `lib.rs`, so items are `crate::codes::X`. The enum is re-exported from the
  crate root (`pub use codes::Name;`).
- Row grammar: `NAME[(params)] [wire "TEXT" | shares OTHER] => CLASS, Severity,
  "message", "hint" [, description = ".."] [, details { k: "v" }];`
  Params: `name: i32|i64|u32|u64|usize|f64|bool|str|ulid` (typed; lands in
  `details`), `#[detail] name: T` (typed, details only, may be absent from the
  text), or untyped `name` (any `impl Display`; stored as text, not in details;
  makes the enum carry a lifetime `<'a>` because the field is `&'a str`).
  Every param must appear in the message or hint unless `#[detail]`.
- Wire text: upper-case segments joined by `.`, each starting with a letter.
  Rows without `wire` get a wire derived from the row name; every row in this
  wave writes its `wire` explicitly so the code string is visible in source.
- The generated enum: variants are UpperCamel struct variants of the row names
  (`CONFLICT` -> `Conflict {}`), derives `Clone, Copy, Debug, PartialEq`, has
  `const fn code(&self) -> Code`, `fn of(&Error) -> Option<Self>`, `Display`,
  `std::error::Error`, and `From<Enum> for sc_error::Error`. So `?` converts it.
- `sc_error::Error` has no serde and no `PartialEq`; its JSON is `to_json()`
  (sc-error/1: `schema, code, class, severity, message, details, hints, cause`).
- `sc_error::standard` provides classes `INTERNAL, ARGUMENT, IO, USAGE` and codes
  `ERR_INTERNAL, ERR_ARGUMENT, ERR_IO, ERR_USAGE`.
- `sc_error::check::conflicting_classes(&[Catalog])` reports a class name that
  two crates declare with different descriptions. Every crate that declares a
  shared class name copies its description verbatim (rule C1 below).

### Rule C1: shared class names and descriptions (applies to all tracks)

The service classes used by the sc-command status table (REQ-CMD-0022) are
declared by several crates. Each declaring crate copies these descriptions
byte for byte:

| Class | Description (verbatim) |
|---|---|
| `INVALID_INPUT` | `"The request or input is invalid; correct it before retrying."` |
| `NOT_FOUND` | `"The named item does not exist."` |
| `CONFLICT` | `"The operation conflicts with the current state; it may succeed if retried later."` |
| `UNAVAILABLE` | `"A dependency or resource is unavailable or timed out; retrying later may succeed."` |
| `INTERNAL` | the description of `sc_error::standard::INTERNAL`, verbatim: `"An unexpected internal failure, including a panic caught at an adapter boundary."` |

**OPEN (C1):** no record gives the four non-INTERNAL description texts. Recommend
the texts above, owned by sc-command's `codes.rs` (it is the crate whose table
names the five classes, REQ-CMD-0022), and a test in sc-command asserting
`sc_error::check::conflicting_classes(&[codes::CATALOG, <each wave-1 catalog it can see>])`
is empty. Wave-2 crates add their catalogs to the same check in their own tests.

---

## 1. Track ext-http: `sc-error-http`

Location `crates/sc-error-http/` (own workspace, not a root member; REQ-SEH-0006,
D7). Records move to `crates/sc-error-http/docs/`.

### 1.1 Cargo manifest [REQ-SEH-0001, REQ-SEH-0004, REQ-RUN-0394..0396, REQ-RUN-0702, REQ-RUN-0708]

```toml
[package]
name = "sc-error-http"
version = "0.2.0"
edition = "2024"
license = "MIT"
description = "HTTP status mapping and sc-error/1 response bodies for sc-error."
repository = "https://github.com/randlee/sc-runtime"
readme = "README.md"
# six metadata fields of REQ-RUN-0394: name, version, license, description, repository, readme

[workspace]            # own workspace (D7, REQ-SEH-0006)

[dependencies]
sc-error = ">=0.2.0"
serde = { version = "1", features = ["derive"] }
serde_json = { version = "1", features = ["preserve_order", "float_roundtrip"] }  # D49
axum = { version = "0.8", optional = true, default-features = false }
http = "1"

[features]
default = []
axum = ["dep:axum"]
```

No `sc-runtime` crate dependency (REQ-SEH-0001). Version of `axum` and `http`
match the root workspace's (`axum` 0.8 at develop).

### 1.2 Status table [REQ-SEH-0002, NFR-RUN-0003]

```rust
use sc_error::{Class, Error, standard};

/// A caller-supplied class -> HTTP status table. [REQ-SEH-0002]
pub type StatusTable = [(Class, u16)];

/// Default table: exactly these four rows. [REQ-SEH-0002]
pub const DEFAULT_STATUS: &StatusTable = &[
    (standard::ARGUMENT, 400),
    (standard::USAGE, 400),
    (standard::IO, 500),
    (standard::INTERNAL, 500),
];

/// Status for an error; a class missing from `table` gives 500. [REQ-SEH-0002]
pub fn status(error: &Error, table: &StatusTable) -> u16;

/// Status for a class *name* (from an `ErrorDocument`); missing gives 500.
/// [REQ-SEH-0002; needed by REQ-CMD-0022, whose envelope holds only the document]
pub fn status_for_class(class: &str, table: &StatusTable) -> u16;
```

Choices: the table is keyed by `Class` (not `&str`) so a crate builds it from its
own generated constants and can test coverage with
`sc_error::check::uncovered_classes`. Lookup compares `Class::name()`. Linear
scan, first match wins.

### 1.3 Response body [REQ-SEH-0003]

```rust
/// A rendered error response: status plus the sc-error/1 body.
pub fn response(error: &Error, table: &StatusTable) -> http::Response<String>;
```

Body is byte-equal to `error.to_json()`; header `content-type: application/json`.

**OPEN (H1):** return type. Recommend `http::Response<String>` (framework neutral,
the `http` crate is already in every server stack) over a crate-local
`{ status, body }` struct. Test asserts status, header and `body == error.to_json()`.

### 1.4 axum adapter [REQ-SEH-0004]

```rust
#[cfg(feature = "axum")]
/// Orphan rule: `IntoResponse` cannot be implemented for `sc_error::Error` here,
/// so a local wrapper carries the error and the table.
pub struct HttpError {
    pub error: Error,
    pub table: &'static StatusTable,
}

#[cfg(feature = "axum")]
impl HttpError {
    pub fn new(error: Error) -> Self;                       // table = DEFAULT_STATUS
    pub fn with_table(error: Error, table: &'static StatusTable) -> Self;
}

#[cfg(feature = "axum")]
impl From<Error> for HttpError { /* DEFAULT_STATUS */ }

#[cfg(feature = "axum")]
impl axum::response::IntoResponse for HttpError {
    fn into_response(self) -> axum::response::Response; // = response(&self.error, self.table)
}
```

The default build compiles without axum (test: `cargo check --no-default-features`).
NFR-RUN-0003's "no wrapper types" targets wrappers of chosen crates' types for
re-export; this is the only way to satisfy REQ-SEH-0004 under the orphan rule
and is a named adapter, not a re-wrapped API.

### 1.5 `ErrorDocument` [REQ-SEH-0005, D1]

```rust
/// The sc-error/1 document as a serde value. [REQ-SEH-0005, D1]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct ErrorDocument {
    pub schema: String,                 // "sc-error/1"
    pub code: String,
    pub class: String,
    pub severity: String,               // "error" | "warning" | "info"
    pub message: String,
    pub details: serde_json::Value,     // object; REQ-SEH-0005 names serde_json::Value
    pub hints: Vec<String>,
    pub cause: Vec<serde_json::Value>,  // items: nested doc or {message, kind, os_error}
}

impl From<&Error> for ErrorDocument;    // == serde_json::from_str(&error.to_json())
impl ErrorDocument {
    /// The document's JSON text; equals `Error::to_json` for a converted error.
    pub fn to_json(&self) -> String;
}
```

Choices:

- Field order is the sc-error/1 key order; `preserve_order` keeps the key order
  inside `details` and nested causes (without it `Value` sorts keys). [D49]
- `ErrorDocument::to_json` serializes through `serde_json::Serializer::with_formatter`
  with a private `Formatter` overriding `write_char_escape` (U+0008/U+000C as
  `\u0008`/`\u000c`, not `\b`/`\f`) and `write_f64` (`{:?}`, so `1e21` not
  `1e+21`). Only `ErrorDocument::to_json` is byte-equal to `Error::to_json`;
  other serializations of the struct (axum `Json`, sc-command's envelope body)
  are semantically equal JSON, not byte-equal. [D49, prototype ca80783]
- Unknown keys on input are ignored (no `deny_unknown_fields`): sc-error/1 says
  readers ignore keys they do not know.
- `From<&Error>` parses `error.to_json()`. A parse failure cannot happen for
  well-formed output; the impl still never panics: on `Err` it builds the
  document field by field from `Error::fields()` (NFR-CMD-0003 style).
- `#[non_exhaustive]` plus pub fields: readers destructure; constructors outside
  the crate go through `From<&Error>` or deserialization.

**OPEN (H2):** `severity` as `String` or a serde enum. Recommend `String`:
REQ-SEH-0005 requires deserialize-serialize to be lossless, and a reader that
ignores unknown values must not fail on a future severity.

**Prototype (P1):** round trip `From<&Error>` == parse of `to_json` and
deserialize->serialize byte equality for an error with an `f64` detail, a
`u64` above `i64::MAX`, a `ulid` detail, two hints, and a two-level cause
(error cause plus io cause). Proven in `scratch/phase-m-wave-1-proto` commit
ca80783 (4 document + 3 http tests); it found the D49 formatter and features.

### 1.6 Docs, README, CI [REQ-SEH-0006, D7, D33]

- `crates/sc-error-http/README.md`, `docs/requirements.md` (records moved from
  `docs/sc-error-http/`).
- `.github/workflows/sc-error-ext.yml` (shared by the four ext modules): one job
  per module, `working-directory: crates/sc-error-http`, `cargo test --all-features`
  and `cargo test --no-default-features`; path filter on the module folder.
- Root `Cargo.toml` `[workspace]` gains `exclude = ["crates/sc-error-http",
  "crates/sc-error-cli", "crates/sc-error-py"]`: an in-tree path dependency
  otherwise makes the crate a member and clashes with its own `[workspace]`
  ("multiple workspace roots"). Each ext crate keeps its own `Cargo.lock`, so CI
  runs `cargo test` in its folder. Owned by the sc-command track (first path
  user); the cli and py tracks verify their entries. [D50, prototype c277710]

Item count: 8 (manifest, StatusTable/DEFAULT_STATUS, status fns, response,
HttpError, ErrorDocument, docs move, CI job).

---

## 2. Track ext-cli: `sc-error-cli`

Location `crates/sc-error-cli/` (own workspace; REQ-SEC-0004, D7).

### 2.1 Manifest [REQ-SEC-0001, REQ-RUN-0394..0396, REQ-RUN-0702]

```toml
[package]
name = "sc-error-cli"
version = "0.2.0"
license = "MIT"
# + description, repository, readme, edition

[workspace]

[dependencies]
sc-error = ">=0.2.0"     # the only normal dependency (REQ-SEC-0001)
```

### 2.2 Exit-code table [REQ-SEC-0002, REQ-RUN-0709]

```rust
use sc_error::{Class, Error, standard};

pub type ExitTable = [(Class, u8)];

/// Default: ARGUMENT and USAGE -> 2; every other class -> 1. [REQ-SEC-0002]
pub const DEFAULT_EXIT: &ExitTable = &[(standard::ARGUMENT, 2), (standard::USAGE, 2)];

/// Exit code for an error; a class missing from `table` gives 1.
pub fn exit_code(error: &Error, table: &ExitTable) -> u8;

/// Exit code for a class name, for failures that arrive as a document
/// (the CLI's daemon replies). Missing gives 1.
pub fn exit_code_for_class(class: &str, table: &ExitTable) -> u8;
```

Choice: `u8`, so the caller writes `std::process::ExitCode::from(code)`. The
class-name form exists because the generated CLI receives daemon failures as
`ErrorDocument` and this crate may depend only on sc-error (REQ-SEC-0001).

### 2.3 Rendering [REQ-SEC-0003, D29, D39]

```rust
use std::io::{self, Write};

/// Text form: the message on one line, then each hint on its own line.
pub fn write_text(out: &mut dyn Write, error: &Error) -> io::Result<()>;
/// Same, from parts (document fields). [REQ-SEC-0003]
pub fn write_text_parts(out: &mut dyn Write, message: &str, hints: &[&str]) -> io::Result<()>;
/// JSON form: `error.to_json()` on one line, newline-terminated.
pub fn write_json(out: &mut dyn Write, error: &Error) -> io::Result<()>;

/// Renders to stderr (`json` picks the form) and returns the exit code.
/// Used only for failures outside an operation (D29, D39).
pub fn report(error: &Error, json: bool, table: &ExitTable) -> u8;
```

Tests drive `write_*` with a `Vec<u8>` (deterministic); `report` is a thin
wrapper over `io::stderr().lock()`. Hint lines are written as-is, no prefix.

**OPEN (L1):** whether hint lines carry a prefix (e.g. `hint: `). REQ-SEC-0003
says "each hint line"; recommend no prefix (take the record literally).

### 2.4 Docs, CI [REQ-SEC-0004, D33]

Records into `crates/sc-error-cli/docs/`; job in `sc-error-ext.yml`, `cargo test`
in the folder.

Item count: 6 (manifest, table, exit fns, renderers, report, docs+CI).

---

## 3. Track ext-py: `sc-error-py`

Location `crates/sc-error-py/` (own workspace; REQ-SEP-0004, D4, D7).

### 3.1 Manifest [REQ-SEP-0001, NFR-RUN-0003, REQ-RUN-0394..0396]

```toml
[package]
name = "sc-error-py"
version = "0.2.0"
edition = "2024"
license = "MIT"

[workspace]

[lib]
crate-type = ["rlib"]   # consumed by Rust crates that expose their own Python modules

[dependencies]
sc-error = ">=0.2.0"
pyo3 = { version = "0.30.1", features = ["macros"] }   # same version as sc-script / sc-config-py
serde_json = ">=1"   # from_json parsing; sc-error has no parser (D47)

[dev-dependencies]
pyo3 = { version = "0.30.1", features = ["macros", "auto-initialize"] }
```

### 3.2 `ScError` value class [REQ-SEP-0002, D3]

```rust
use pyo3::prelude::*;

/// Frozen Python value: assignment raises AttributeError. [REQ-SEP-0002]
#[pyclass(frozen, name = "ScError", module = "sc_error")]
#[derive(Clone, Debug)]
pub struct ScError {
    #[pyo3(get)] pub code: String,
    #[pyo3(get, name = "class_")] pub class: String,     // D3
    #[pyo3(get)] pub severity: String,
    #[pyo3(get)] pub message: String,
    #[pyo3(get)] pub hints: Vec<String>,
    details_json: String,   // JSON text of the details object
    json: String,           // Error::to_json(), kept verbatim
}

#[pymethods]
impl ScError {
    /// `details` as a Python dict (json.loads of the details object).
    #[getter] fn details<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>>;
    /// Equals `sc_error::Error::to_json` of the source error. [REQ-SEP-0002]
    fn to_json(&self) -> String;
    fn __repr__(&self) -> String;
}

impl From<&sc_error::Error> for ScError;
```

`details_json` is built from `Error::fields().details` with `Field::to_json`.

### 3.3 Failures returned, not raised [REQ-SEP-0003, Strategies section 8]

```rust
/// Parses an sc-error/1 document with serde_json. Bad input returns the
/// ScError of `sc_error::Error::argument("text", "sc-error/1 document", ..)`
/// (class ARGUMENT); it never raises. [REQ-SEP-0003, D47]
#[pyfunction]
pub fn from_json(text: &str) -> ScError;

/// Registers `ScError` and `from_json` on a host crate's module.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()>;
```

**OPEN (Y1):** REQ-SEP-0003 needs "a function with bad input"; no record names
it. Recommend `from_json` as above; its test passes `"not json"` and asserts the
returned value's `code == sc_error::standard::ERR_ARGUMENT.wire()` (the wire is
`"ERR_ARGUMENT"`; the test reads `wire()`, never a literal; D40). Decided D46.

**Prototype (P2):** Python-side tests run inside `cargo test` (the CI step,
REQ-SEP-0004) through `Python::attach` with `auto-initialize`: frozen
assignment raising `AttributeError`, `class_` attribute name, `details` dict.
pyo3 0.30 `frozen` + `get, name=` on a field is the unproven part.
Proven in `scratch/phase-m-wave-1-pyts` commit 5c5fe3a: `cargo test` 3 passed
(a planted wrong assertion failed, then reverted).

### 3.4 Docs, CI [REQ-SEP-0004]

Records into the module `docs/`; CI job `cargo test` in the folder (needs a
Python 3.11+ on the runner, `actions/setup-python`).

Item count: 6 (manifest, ScError, From<&Error>, from_json, register, docs+CI).

---

## 4. Track ext-ts: `@synaptic-canvas/sc-error`

Location `packages/sc-error-ts/` (REQ-SET-0001, D4, D15).

### 4.1 package.json [REQ-SET-0001, REQ-RUN-0396]

```json
{
  "name": "@synaptic-canvas/sc-error",
  "version": "0.2.0",
  "license": "MIT",
  "type": "module",
  "main": "dist/index.js",
  "types": "dist/index.d.ts",
  "files": ["dist", "schema"],
  "scripts": {
    "gen": "json2ts -i schema/error-1.json -o src/generated.ts --bannerComment \"\"",
    "check:gen": "npm run gen && git diff --exit-code src/generated.ts",
    "build": "tsc -p .",
    "test": "npm run check:gen && npm run build && node --test dist/test/"
  },
  "devDependencies": { "json-schema-to-typescript": "^15", "typescript": "^5",
                       "ajv": "^8", "@types/node": "*" }
}
```

No `sc-runtime` package dependencies (REQ-SET-0001). `schema/error-1.json` is
copied verbatim from the sc-error 0.2.0 crate (its `schema/error-1.json`).
`tsconfig.json` uses `"module": "NodeNext"`, `"moduleResolution": "NodeNext"`,
`outDir: "dist"`, includes `src` and `test`.

### 4.2 Exported type and guard [REQ-SET-0002, REQ-SET-0003, D15]

```ts
// src/generated.ts — generated; never edited by hand. [REQ-SET-0003]
export interface ScError {
  schema: "sc-error/1";
  code: string;
  class: string;
  severity: "error" | "warning" | "info";
  message: string;
  details: { [k: string]: unknown };
  hints: string[];
  cause: (ScError | { message: string; kind?: string; os_error?: number | null; [k: string]: unknown })[];
  [k: string]: unknown;
}

// src/index.ts — json2ts names the root type from the schema title
// (ScError1ErrorDocument); index.ts re-exports it under the stable name. [D47]
import type { ScError1ErrorDocument } from "./generated.js";
export type ScError = ScError1ErrorDocument;
/** True exactly when `value` is valid against schema/error-1.json. [REQ-SET-0002] */
export function isScError(value: unknown): value is ScError;
```

The interface above shows the intended shape; the committed text is whatever
`json2ts` emits. No per-crate code constants (D15).

Choice: `isScError` is hand-written and tested against the schema with a
validator in dev-dependencies (`ajv` 2020 mode) over a fixed corpus of valid and
invalid documents: every invalid case differs from a valid one in one key.

**OPEN (T1):** hand-written guard vs. generated validator code. Recommend
hand-written guard plus the ajv equivalence test (keeps runtime dependencies at
zero); add `ajv` to NFR-RUN-0003's list only as a dev dependency (D41 covers
third-party lists).

**Prototype (P3):** proven in `scratch/phase-m-wave-1-pyts` commit f7f4eee:
`json2ts` emits the recursive `cause` as a self-reference to the root type;
`npm test` 32 pass (guard vs ajv corpus).

### 4.3 Docs, CI [REQ-SET-0004]

`packages/sc-error-ts/docs/` holds the records; job in `sc-error-ext.yml` runs
`npm ci && npm test` in the package folder. `check:gen` runs `git diff`, so the
job needs a git checkout (actions/checkout), not a bare tarball.

Item count: 5 (package.json, generated type, guard, stale check, docs+CI).

---

## 5. Track sc-command

Changes `crates/sc-command/**`, `boundaries/sc-command/**`, `docs/api/sc-command.txt`,
`packages/sc-runtime-ui/schema/envelope.openapi.json`.

### 5.1 Manifest [NFR-CMD-0005, NFR-CMD-0002, ADR-CMD-0003, D11, D12]

Default deps exactly: `serde`, `serde_json`, `sc-observability-types = "=1.5.0"`,
`sc-error = ">=0.2.0"`, `sc-error-http = ">=0.2.0"`. `server` feature adds
`axum`, `rmcp`, `utoipa-axum`, `schemars`, `utoipa`. `sc-error-http` is used
without its `axum` feature. Boundary manifest
`boundaries/sc-command/sc-command.toml`: add `sc-error`, `sc-error-http` to
`allowed_dependencies`; facade drops `OpError`, `ErrorKind`, `CODE_INPUT_INVALID`,
`DISCRIMINANT_CODE`, `DUPLICATE_NAME_CODE`, `SERIALIZATION_CODE`; adds `codes`,
`CommandError`, `ErrorDocument`.

### 5.2 Codes [D11, REQ-CMD-0008, REQ-CMD-0009, REQ-CMD-0015, REQ-CMD-0023, REQ-RUN-0203, REQ-RUN-0338, ADR-CMD-0002]

`crates/sc-command/src/codes.rs`:

```rust
sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The named item does not exist.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum CommandError;

    // REQ-CMD-0001: deserialization rejects ok mismatch / missing / unknown / wrong type.
    ENVELOPE_DISCRIMINANT(detail) wire "ENVELOPE.DISCRIMINANT"
        => INVALID_INPUT, Error, "invalid envelope: {detail}",
           "Send version, ok, data, and error. Success sets error to JSON null. Failure sets data to JSON null.";

    // REQ-CMD-0023, REQ-CMD-0025: payload failed to serialize.
    ENVELOPE_SERIALIZATION wire "ENVELOPE.SERIALIZATION"
        => INTERNAL, Error, "the response payload could not be serialized to JSON",
           "Return a payload that serializes to JSON.";

    // REQ-RUN-0203, REQ-RUN-0338/0344/0346/0350..0352: framework input rejection.
    INPUT_INVALID(detail) wire "INPUT.INVALID"
        => INVALID_INPUT, Error, "{detail}",
           "Correct the input to match the operation's schema.";

    // REQ-CMD-0015: Ops::build duplicate operation name.
    OPS_DUPLICATE_NAME(name) wire "OPS.DUPLICATE_NAME"
        => INVALID_INPUT, Error, "operation name `{name}` is registered twice",
           "Register each operation name once.";
}
```

`lib.rs`: `pub mod codes; pub use codes::CommandError;`

Choices: all five classes are declared here so the status table (5.6) is built
from `codes::*` constants. The two ENVELOPE hints are the superseded
ADR-CMD-0001 recovery texts (the only record-given text). `detail`/`name` are
untyped params (text), so `CommandError<'a>`.

**OPEN (M1):** class of `ENVELOPE.DISCRIMINANT`. Recommend `INVALID_INPUT`: it is
raised on malformed input, and REQ-CMD-0022's table then gives 400.
**OPEN (M2):** enum name. Recommend `CommandError` (crate name + `Error`, the
pattern `StorageError`/`InvokeError` records use).
**OPEN (M3):** hint texts of `INPUT.INVALID` and `OPS.DUPLICATE_NAME` are not
record-given; recommend the texts above.
**OPEN (M4):** the `&str` code constants. Recommend removing
`CODE_INPUT_INVALID`, `DISCRIMINANT_CODE`, `DUPLICATE_NAME_CODE`,
`SERIALIZATION_CODE` (REQ-CMD-0008: no hand-written code type; D40: match by
generated code). Consumers in wave 2 switch to `sc_command::codes::INPUT_INVALID`
/ `CommandError::of`: `sc-runtime` router.rs:406, desktop bridge.rs:85, template
api-types/cli/daemon response_schema, template daemon composition.rs.
`ENVELOPE_VERSION` ("1") stays (REQ-CMD-0003).

### 5.3 Envelope [REQ-CMD-0001, 0002, 0003, 0006, 0007, 0010, 0019, D1, D10]

```rust
pub use sc_error_http::ErrorDocument;

#[derive(Clone, Debug, PartialEq)]
pub enum Envelope<T> {
    Success { version: String, data: T },
    Failure { version: String, error: ErrorDocument },   // D1
}

impl<T> Envelope<T> {
    pub fn success(data: T) -> Self;
    pub fn failure(error: ErrorDocument) -> Self;
    pub fn version(&self) -> &str;
    pub fn is_ok(&self) -> bool;
    pub fn data(&self) -> Option<&T>;
    pub fn error(&self) -> Option<&ErrorDocument>;
    pub fn into_result(self) -> Result<T, Box<ErrorDocument>>;     // D10, D72, NFR-CMD-0012
}

/// No bound on T; version "1". [REQ-CMD-0003, D8]
impl<T> From<Result<T, sc_error::Error>> for Envelope<T>;           // Err(e) -> Failure{ error: (&e).into() }

impl<T: Serialize> Serialize for Envelope<T>;      // keys exactly version, ok, data, error; nulls present
impl<'de, T: DeserializeOwned> Deserialize<'de> for Envelope<T>;
```

Deserialization keeps today's `EnvelopeWire` (`deny_unknown_fields` on the
envelope only) with `error: Option<ErrorDocument>`. Every rejection (ok
mismatch, missing key, unknown key, wrong type) returns a serde error whose text
starts with the wire of `codes::ENVELOPE_DISCRIMINANT` followed by `: `, built
as `codes::envelope_discriminant(detail).to_string()` prefixed with the wire
(Display is message only, so the prefix is added explicitly).

**OPEN (M5):** re-export `ErrorDocument` from sc-command. Recommend yes: the
public surface table in `docs/sc-command/architecture.md` lists "ErrorDocument
(from sc-error-http) | default", and the generated CLI has no sc-error-http
dependency (REQ-RUN-0354). ANC-005 bans re-exporting sc-error only.

Test for REQ-CMD-0009: `Error::from_code(..)` with hints `"run my-app daemon start"`,
`"retry"` -> envelope -> JSON `error.hints == ["run my-app daemon start","retry"]`
in order. REQ-CMD-0010: a typed detail survives.

### 5.4 Ops [REQ-CMD-0012, REQ-CMD-0015, NFR-CMD-0012]

```rust
impl<S> Ops<S> {
    pub fn add<Req, Resp, F, Fut>(self, name: OpName, handler: F) -> Self
    where Fut: Future<Output = Result<Resp, sc_error::Error>> + Send, /* existing bounds */;
    pub fn build(self) -> Result<Built<S>, sc_error::Error>;   // Err = codes::ops_duplicate_name(name)
}
```

### 5.5 Remove [REQ-CMD-0008, REQ-CMD-0009, NFR-RUN-0009]

Delete `error.rs` (`OpError`, `ErrorKind`, `from_transport_strings`,
`MapOnly`, `required_nullable`, their schema impls) and every `ErrorCode` /
`Remediation` / `RecoverableSteps` use. `sc-observability-types` stays for the
observability module only.

### 5.6 HTTP response, feature `server` [REQ-CMD-0004, 0021, 0022, 0023]

```rust
/// Exactly five rows; missing class -> 500. [REQ-CMD-0022]
pub(crate) const STATUS: &sc_error_http::StatusTable = &[
    (codes::INVALID_INPUT, 400),
    (codes::NOT_FOUND, 404),
    (codes::CONFLICT, 409),
    (codes::UNAVAILABLE, 503),
    (codes::INTERNAL, 500),
];

impl<T: Serialize> axum::response::IntoResponse for Envelope<T> {
    // Success -> 200; Failure -> status_for_class(&error.class, STATUS).
    // Body = serde_json::to_value(&self); content-type application/json.
    // to_value Err -> 500 with body = failure envelope of
    //   codes::envelope_serialization().with_source(err)  (no panic, NFR-CMD-0003)
}
```

The static fallback body (`SERIALIZATION_FAILURE_BODY`) is rewritten as an
sc-error/1 document with code `ENVELOPE.SERIALIZATION`, class `INTERNAL`, used
only if serializing the fallback envelope itself fails. A test asserts it
equals `to_json` of `codes::envelope_serialization()` wrapped in the envelope.

### 5.7 MCP [REQ-CMD-0005, 0024, 0025]

```rust
mod sealed { pub trait Sealed {} }
pub trait IntoMcp: sealed::Sealed {
    fn into_mcp(self) -> Result<rmcp::model::CallToolResult, rmcp::ErrorData>;
}
impl<T: Serialize> IntoMcp for Result<T, sc_error::Error>;
// Ok -> CallToolResult::structured(envelope json); Err(e) -> structured_error(envelope json).
// Same JSON as into_response's body. Err(ErrorData) only when serialization fails:
// ErrorData::internal_error(message, Some(to_value(ErrorDocument::from(&codes::envelope_serialization()))))
```

### 5.8 OpenAPI [REQ-CMD-0013, REQ-RT-0014, ADR-CMD-0004]

The `ScError` component replaces `OpError` and `ErrorKind`. Because
`ErrorDocument` lives in sc-error-http (no schemars/utoipa there), sc-command
hand-writes the schema and inserts it:

```rust
// server feature
pub(crate) fn sc_error_schema() -> utoipa::openapi::schema::Schema;  // object, 8 required keys,
//   cause.items = anyOf[$ref "#/components/schemas/ScError",
//     {type: object, required: [message], properties {message, kind, os_error},
//      additionalProperties: false}]            // D51, prototype c277710
// EnvelopeFailure.error -> $ref "#/components/schemas/ScError"
// oneOf is wrong (a nested document also has `message`, matching both); utoipa 6
// drops `not` silently and rejects boolean schemas, so the second branch is
// closed with additionalProperties: false. A test validates a real nested
// ErrorDocument against the generated component, so a dropped keyword fails.
// envelope.openapi.json is regenerated in the same bead as the Envelope change.
// schemars JsonSchema for Envelope<T> uses a "ScError" definition with the same shape.
```

`examples/envelope_openapi.rs` output must equal the committed
`packages/sc-runtime-ui/schema/envelope.openapi.json` (regenerated in this
change, reviewed by diff; not a golden regeneration because the contract change
is the record's requirement).

**Prototype (P4):** schemars 1.2.3 definition plus utoipa component with the
recursive `cause` `$ref` to `ScError`, deterministic output.

### 5.9 Snapshot [D22]

Update `docs/api/sc-command.txt` in the same change.

Item count: 12 (manifest/boundary, codes, CommandError re-export, Envelope API,
serde, From<Result>, Ops, removals, IntoResponse+table, fallback body, IntoMcp,
OpenAPI) + snapshot = 13.

---

## 6. Track sc-storage

Changes `crates/sc-storage/**`, `boundaries/sc-storage/**`, `docs/api/sc-storage.txt`.

### 6.1 Manifest [REQ-RUN-0005, REQ-RUN-0708]

Add `sc-error = ">=0.2.0"` (normal). Boundary `allowed_dependencies` gains
`sc-error`; facade: `StorageError` stays, `StorageErrorKind` removed, `codes` added.

### 6.2 Codes [REQ-STO-0004, REQ-STO-0113, REQ-DBSX-0007, REQ-STO-0108, D9, D21]

`crates/sc-storage/src/codes.rs`:

```rust
#[sc_lint(record("REQ-STO-0004"))]   // REQ-STO-0108 statement 3; kept only if sc-lint reads it (D21)
sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum StorageError;

    CONSTRAINT(detail) wire "STO.CONSTRAINT"
        => CONFLICT, Error, "constraint violated: {detail}",
           "Change the row so it satisfies the table's constraints.";
    TIMEOUT(detail) wire "STO.TIMEOUT"
        => UNAVAILABLE, Error, "storage wait timed out: {detail}",
           "Retry the operation later.";
    CLOSED(detail) wire "STO.CLOSED"
        => UNAVAILABLE, Error, "storage is closed: {detail}",
           "Open the store again before retrying.";
    STORE_UNAVAILABLE(detail) wire "STO.UNAVAILABLE"
        => UNAVAILABLE, Error, "storage is unavailable: {detail}",
           "Retry the operation later.";
    WRITE_CONFLICT(detail) wire "STO.CONFLICT"
        => CONFLICT, Error, "write conflict: {detail}",
           "Retry the whole operation.";
    SCHEMA_MISMATCH(detail) wire "STO.SCHEMA_MISMATCH"
        => INTERNAL, Error, "schema mismatch: {detail}",
           "Apply the expected schema before retrying.";
    INVALID(detail) wire "STO.INVALID"
        => INVALID_INPUT, Error, "{detail}",
           "Correct the row description or input before retrying.";
    OTHER(detail) wire "STO.OTHER"
        => INTERNAL, Error, "{detail}",
           "Report the failure with its cause.";
}
```

Name collision, proven (prototype 07f3aa4): a row and a class both named
`CONFLICT` fail ("clashes with another generated name"). Per D44 the row is
`WRITE_CONFLICT` (variant `StorageError::WriteConflict`, wire `STO.CONFLICT`,
class `CONFLICT`) and the `UNAVAILABLE` row is `STORE_UNAVAILABLE` (variant
`StoreUnavailable`, wire `STO.UNAVAILABLE`). `CONSTRAINT` keeps class `CONFLICT`.
Rows as listed above are final. `#[sc_lint(record(..))]` on the macro call
compiles (S2, against the in-repo stub attribute crate; whether real sc-lint
reads it is checked when sc-lint ships it).

Message text: `detail` is the adapter's text; the 4,096-byte cap is not a
storage requirement. `retryable` is not a field any more.

### 6.3 `retryable()` and retry helper [REQ-STO-0004, REQ-STO-0112, REQ-STO-0113, REQ-DBSX-0007, D9]

```rust
impl StorageError<'_> {
    /// True for WriteConflict and Timeout (pool deadline). [D9]
    pub fn retryable(&self) -> bool;
}

/// Counts a completed attempt; true when the error is a WriteConflict and
/// fewer than 5 attempts are done. Replaces `StorageError::retry(&mut self, ..)`.
#[sc_lint(record("REQ-STO-0112"))]
pub fn retry_conflict(error: &sc_error::Error, attempts: &mut usize) -> bool;
```

Choices: pool deadline is the `TIMEOUT` row (REQ-DBSX-0007), so wave-2 sqlx
returns `codes::timeout(..)`. The old `retry` mutated `retryable = true`; with
`retryable()` derived from the variant that mutation disappears. The 5-attempt
limit is documented on each adapter's `transaction` (REQ-STO-0112).

### 6.4 Constructors replacing the struct API [REQ-STO-0004, D8]

| Old | New |
|---|---|
| `StorageError::new(kind, code, msg, retryable, recovery)` | `codes::<row>(detail)` -> `sc_error::Error`; adapter-specific text goes in `detail`, adapter code strings (`DBSQ.*`, `STO.SQLX`) become wave-2 adapter rows or `with_field("adapter_code", ..)` (wave 2 decides per adapter) |
| `StorageError::invalid(msg)` | `codes::invalid(msg)` |
| `.with_source(e)` | `Error::with_source(e)` |
| `.kind()` | `StorageError::of(&err)` |
| `.code()` | `err.code().wire()` |
| `.recovery()` | `err.fields().hints` |

Every trait method that returned `Result<_, StorageError>` returns
`Result<_, sc_error::Error>`: `StorageRow::{encode, decode, check, values,
key_values}`, `Reader`, `Writer`, `SqlReader`, `SqlWriter`, `Transactional`,
`Tx` (async and sync forms, each declaration keeping its record attribute,
REQ-STO-0108). No signature other than the error type changes
(REQ-STO-0104, 0109..0111 unchanged).

### 6.5 Conformance [REQ-STO-0006, REQ-STO-0113]

`conformance.rs:134` asserts `StorageError::of(&err) == Some(StorageError::WriteConflict { .. })`
and `retryable()`; test adapters' `"STO.TEST_CONFLICT"`/`TEST.*` strings become
`codes::write_conflict(..)` etc. Test for REQ-STO-0004: adapter failure ->
`StorageError::of` returns a variant and `err.class() == codes::<CLASS>`.

### 6.6 Records in code [REQ-STO-0106, REQ-STO-0108, D21]

`StorageErrorKind` (which carried `#[sc_record(record("REQ-STO-0004"))]`) is
deleted. The generated enum is exempt; attribute on the macro call per 6.2.
Decided S2 (D46): placed; compiles (prototype 07f3aa4).

### 6.7 Snapshot [D22]

Update `docs/api/sc-storage.txt`.

Item count: 9 (manifest/boundary, codes, retryable, retry_conflict, constructor
migration, trait signatures, conformance, record attrs, snapshot).

---

## 7. Track sc-invoke

Changes `crates/sc-invoke/**`, `boundaries/sc-invoke/**`, `docs/api/sc-invoke.txt`.

### 7.1 Manifest [REQ-RUN-0005]

Add `sc-error = ">=0.2.0"` (REQ-RUN-0005 lists it for sc-invoke). `serde` stays
(specs). Boundary allowed_dependencies gains `sc-error`.

### 7.2 Codes [REQ-INV-0010, REQ-INV-0002, 0003, 0006, 0007, D14, ANC-006]

`crates/sc-invoke/src/codes.rs`:

```rust
sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum InvokeError;

    INVALID_SPEC(detail) wire "INVOKE.INVALID_SPEC"
        => INVALID_INPUT, Error, "invalid job spec: {detail}", "Correct the job spec.";
    UNKNOWN_KIND(kind) wire "INVOKE.UNKNOWN_KIND"
        => INVALID_INPUT, Error, "no invoker is registered for kind `{kind}`",
           "Register an invoker for the kind or use a registered kind.";
    DUPLICATE_KIND(kind) wire "INVOKE.DUPLICATE_KIND"                 // REQ-INV-0002
        => CONFLICT, Error, "an invoker for kind `{kind}` is already registered",
           "Register each kind once.";
    SPAWN_FAILED(detail) wire "INVOKE.SPAWN_FAILED"
        => UNAVAILABLE, Error, "the process could not be started: {detail}",
           "Check the program path and permissions.";
    EXITED(#[detail] code: i64, stderr) wire "INVOKE.EXITED"          // REQ-INV-0006, 0008
        => INTERNAL, Error, "{stderr}", "Read the message for the child's error output.";
    KILLED(stderr) wire "INVOKE.KILLED"                                // REQ-INV-0006, D45
        => UNAVAILABLE, Error, "{stderr}", "Run the job again if it is still needed.";
    BAD_OUTPUT(item: usize, detail) wire "INVOKE.BAD_OUTPUT"          // REQ-INV-0003
        => INTERNAL, Error, "output line {item} is not usable: {detail}",
           "Write one JSON object per standard output line, within MAX_OUTPUT_BYTES.";
    PANICKED(detail) wire "INVOKE.PANICKED"                           // Monty only (REQ-INV-0006, D14)
        => INTERNAL, Error, "script panicked: {detail}", "Report the failure with its message.";
    TIMED_OUT(detail) wire "INVOKE.TIMED_OUT"                         // REQ-INV-0007
        => UNAVAILABLE, Error, "{detail}", "Raise the timeout or shorten the job.";
    CANCELLED(detail) wire "INVOKE.CANCELLED"                         // REQ-INV-0007
        => UNAVAILABLE, Error, "{detail}", "Run the job again if it is still needed.";
}
```

`lib.rs`: `pub mod codes; pub use codes::InvokeError;` Delete the struct
`InvokeError`, `ErrorKind`, their Display/Error impls. `Invoker::invoke` and
`Invokers::register` return `Result<_, sc_error::Error>` (REQ-INV-0001, 0002).

Decided D45 (prototype 94f1b56): numeric exit is `Exited { code: i64, .. }`
with `details.code`; signal termination is the separate `Killed` row (no code
detail). `InvokeError::of` recovers both; `Killed` never decodes as `Exited`.

**OPEN (I2):** classes per row (no record gives them). Recommend the table
above; `CANCELLED` UNAVAILABLE vs a 499-like class has no record; keep UNAVAILABLE.

### 7.3 Message rules [REQ-INV-0011, D48]

Messages are capped at 4,096 bytes on a char boundary before construction:

```rust
pub(crate) fn cap(text: &str) -> &str;   // floor_char_boundary(4096)
```

Applied to every untyped `detail`/`stderr` argument (the message then contains
fixed text plus the capped part; the cap applies to the whole message, so the
fixed prefix length is subtracted). Valid UTF-8 holds because params are
`&str`/Display. Kill-failure and not-reaped texts (REQ-INV-0007) go in the
`TIMED_OUT`/`CANCELLED` `detail`.

### 7.4 Serialized form for sc-cron [D14, REQ-CRON-0118]

`InvokeError` loses `Serialize/Deserialize`. The persisted form of a run error
is the sc-error/1 document: `sc_error::Error::to_json()`. sc-cron (wave 2)
changes `Schedule.last_error: Option<InvokeError>` accordingly.

**OPEN (I3):** the Rust type of `Schedule.last_error` (wave 2, recorded here so
sc-invoke exposes nothing extra). Recommend `Option<serde_json::Value>` holding
the parsed document (sc-cron may not depend on sc-error-http per REQ-RUN-0005;
D12). sc-invoke adds no helper.

### 7.5 Tests [REQ-INV-0010]

Inspection: one `error_codes!` call in `crates/sc-invoke/src`. Test: a function
returning `Result<(), sc_error::Error>` does `Err(InvokeError::Exited { .. })?`
and asserts `err.code() == codes::EXITED` (Catalog entry,
`codes::CATALOG.errors` contains it). REQ-INV-0006 and REQ-INV-0011 tests: `exit 3` stderr `bad`
-> `InvokeError::of(&err) == Some(Exited { code: 3, .. })`, `err.message() == "bad"`;
child killed by SIGKILL -> `InvokeError::of(&err) == Some(Killed { .. })`;
10,000 bytes stderr -> 4,096-byte message. All process tests use controlled
child scripts; timeout tests use `tokio::time::pause` (no wall-clock sleeps).

### 7.6 Snapshot [D22]

Update `docs/api/sc-invoke.txt`; README `crates/sc-invoke/README.md:14` error list.

Item count: 8 (manifest/boundary, codes, removals+signatures, cap, last_error
form, Exited/Killed mapping, tests, snapshot).

---

## 8. OPEN list

| Id | Track | Recommendation |
|---|---|---|
| C1 | all | Shared class descriptions as in rule C1, owned by sc-command; `conflicting_classes` test |
| H1 | ext-http | `response` returns `http::Response<String>` |
| H2 | ext-http | `ErrorDocument.severity: String` |
| L1 | ext-cli | hint lines unprefixed |
| Y1 | ext-py | `from_json(text) -> ScError`, bad input -> ERR_ARGUMENT value |
| T1 | ext-ts | hand-written `isScError` + ajv equivalence test (dev dep) |
| M1 | sc-command | ENVELOPE.DISCRIMINANT class INVALID_INPUT |
| M2 | sc-command | enum name `CommandError` |
| M3 | sc-command | INPUT.INVALID / OPS.DUPLICATE_NAME hint texts as written |
| M4 | sc-command | remove `&str` code constants; keep ENVELOPE_VERSION |
| M5 | sc-command | re-export `ErrorDocument` |
| S1 | sc-storage | Decided D44: row `WRITE_CONFLICT` (class CONFLICT, wire STO.CONFLICT); `STORE_UNAVAILABLE` |
| S2 | sc-storage | record attribute on macro call only if it compiles |
| I1 | sc-invoke | Decided D45: `EXITED(#[detail] code: i64, ..)` + `KILLED` row, wire INVOKE.KILLED |
| I2 | sc-invoke | row classes as tabled |
| I3 | sc-invoke/sc-cron | `last_error: Option<serde_json::Value>` (wave 2) |

## 9. Prototype list

| Id | Track | What to prove |
|---|---|---|
| P1 | ext-http | ErrorDocument round trip — proven ca80783 (D49) |
| P2 | ext-py | pyo3 frozen pyclass — proven 5c5fe3a (D47) |
| P3 | ext-ts | json2ts recursive cause — proven f7f4eee |
| P4 | sc-command | recursive ScError schemars/utoipa component — proven c277710, aea553d (D51) |
| S | sc-storage / sc-invoke | D44 / D45 enums — proven 07f3aa4, 94f1b56 |

All prototypes are on `scratch/phase-m-wave-1-proto` and `scratch/phase-m-wave-1-pyts`;
the dev bead for each track starts from its prototype commit.
