# `sc-command` Requirements

**ID Range:** REQ-CMD-0001 through REQ-CMD-0006; NFR-CMD-0001 through NFR-CMD-0003  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

Crate-level requirements for `sc-command`. Repo-level requirements are in
[`../requirements.md`](../requirements.md); this crate's architecture and ADRs
are in [`architecture.md`](architecture.md). Extracted from
[`../sc-runtime-design.md`](../sc-runtime-design.md). Entries follow the
shared SC requirement template: each has the sections **Requirement
Statement**, **Rationale** and **Success Criteria**, in that order. Every id
is binding and is never reused.

## Purpose

`sc-command` is the sc-ai-cli response envelope for any JSON-first CLI or API,
together with the two conversions that put it on the wire: into an axum
response and into an rmcp tool result. The daemon uses it to answer; the CLI
uses it to parse the answer and to print it for `--json`.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-CMD-0001 through REQ-CMD-0006 | Requirements | - |
| NFR-CMD-0001 through NFR-CMD-0003 | Non-functional requirements | - |

---

## REQ-CMD-0001: Response envelope type `Envelope<T>` and its JSON shape

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

The crate `sc-command` (directory `crates/sc-command`) MUST export a public
generic type `sc_command::Envelope<T>` from its crate root, available with
default features. It is the sc-ai-cli response envelope: the one JSON shape
every REST response, MCP tool result and CLI `--json` output uses.

`Envelope<T>` MUST implement `serde::Serialize` for any `T: Serialize` and
`serde::Deserialize` for any `T: DeserializeOwned`.

`Envelope<T>` MUST serialise to a JSON object with exactly these four keys
and no others:

| Key | JSON value in the success case | JSON value in the failure case |
|---|---|---|
| `version` | envelope contract version | envelope contract version |
| `ok` | `true` | `false` |
| `data` | the serialised `T` | `null` |
| `error` | `null` | the serialised `OpError` |

`error` is an `OpError`, the typed error with fields `kind`, `code`,
`message`, `details` and `suggested_action`
([REQ-CMD-0002](requirements.md)).

In the success case the `error` key MUST be present with the value `null`. In
the failure case the `data` key MUST be present with the value `null`. Neither
key is ever omitted. (Present-as-`null`, as opposed to omitted, is decided in
this document; the design gives only the key list.)

Key order in the serialised object is not significant. Tests MUST compare
parsed JSON values, not byte strings.

Deserialisation MUST discriminate on the value of `ok`. With `ok: true` the
`data` value, including a JSON `null`, MUST be deserialised as `T`, and the
result is the success case. With `ok: false` the `error` value MUST be
deserialised as `OpError`, and the result is the failure case. A `data` of
`null` therefore never by itself means "failure": for `T = ()` and for
`T = Option<U>` a success envelope legitimately carries `data: null`.
(Decided in this document; it follows from the round-trip obligation below,
which could not otherwise hold for those `T`.)

For any `T: Serialize + DeserializeOwned + PartialEq`, serialising an
`Envelope<T>` to JSON and deserialising it back MUST yield a value equal to
the original, in both the success case and the failure case. This includes
`T = ()` and `T = Option<U>`, for both `Some` and `None`.

`Envelope<T>` MUST implement `Debug` where `T: Debug`, `Clone` where
`T: Clone`, and `PartialEq` where `T: PartialEq`. (Decided in this document;
the round-trip tests below need `PartialEq` and `Debug`. The same traits are
required of `OpError` by [REQ-CMD-0002](requirements.md).)

The contract version is the JSON string `"1"`. Constructors stamp that
value. Deserialization keeps the `version` string from the input, including
a value other than `"1"`.

`Envelope<T>` is an enum `Success { version: String, data: T }` or
`Failure { version: String, error: OpError }`, with a custom serde
implementation. Accessors are `version`, `is_ok`, `data`, and `error`. A
derived `Deserialize` on a struct of `Option` fields is not the
representation, because it would read a success `data: null` as "no data".

Deserialization rejects an object whose `ok` disagrees with its content
(`ok: true` with a non-null `error`, `ok: false` with a non-null `data`, or
`ok: false` with a null `error`), a missing key, an unknown key, or a value
of the wrong JSON type. The serde error includes the stable code
`ENVELOPE.DISCRIMINANT`. The `version` string does not select a different
key set. A value other than `"1"` is kept, and an unknown key is still
rejected. A new envelope key is a new contract. Unknown fields inside
`data` stay lossless ([REQ-CMD-0006](requirements.md)).

`Envelope::into_result` consumes the envelope and returns `Result<T, OpError>`.
It drops `version`.

### Rationale

Agents and scripts consume these responses. One fixed shape with an explicit
`ok` boolean means a caller never has to infer success from an HTTP status
code or from which keys happen to be present. Using the same type in the
daemon (to answer) and in the CLI (to parse and re-print) guarantees both
sides agree on the shape at compile time.

### Success Criteria

1. A unit test in `crates/sc-command` serialises a success envelope built
   from a sample `T` (a struct with at least one field) with
   `serde_json::to_value` and asserts: the object has exactly the keys
   `version`, `ok`, `data`, `error`; `ok` is `true`; `data` equals the
   serialised `T`; `error` is JSON `null`.
2. A unit test serialises a failure envelope built from a sample `OpError`
   and asserts: exactly the same four keys; `ok` is `false`; `data` is JSON
   `null`; `error` equals the serialised `OpError`.
3. A unit test asserts the `version` value is identical in the outputs of
   criteria 1 and 2.
4. A round-trip test, for the success case and for the failure case,
   serialises an `Envelope<T>` with `serde_json::to_string`, deserialises the
   string with `serde_json::from_str::<Envelope<T>>`, and asserts equality
   with the original value.
5. A round-trip test does the same for a success `Envelope<()>` and asserts:
   the serialised `data` is JSON `null`, `ok` is `true`, and the
   deserialised value equals the original success envelope (it is not the
   failure case and deserialisation does not fail).
6. A round-trip test does the same for `Envelope<Option<Sample>>` three
   times: success with `Some(sample)`, success with `None` (serialised
   `data` is JSON `null`, and the deserialised value equals the original
   success envelope holding `None`), and the failure case.
7. A compile-time check in a test requires
   `Envelope<Sample>: Debug + Clone + PartialEq` for a `Sample` that derives those three traits (for example
   a function `fn assert_traits<X: Debug + Clone + PartialEq>()` called with
   `Envelope<Sample>`).
8. `cargo test -p sc-command` (default features) runs the tests above and
   exits 0.
9. A unit test calls `into_result` on a success envelope and on a failure
   envelope and asserts `Ok(T)` and `Err(OpError)`.

---

## REQ-CMD-0002: Typed error `OpError` and its five fields

2026-10-31 amendment: ADR-RUN-0017 temporarily replaces the caret-only
types requirement below with exact registry `=1.5.0`. OpError wire fields and
serialization remain unchanged; upstream cleanup removes the pin.

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- The crate `sc-command` MUST export a public type `sc_command::OpError` from its crate root, available with default features.

**MUST statements:**

- `OpError` MUST serialise to a JSON object.
- `OpError` MUST serialise with only the five wire keys defined by REQ-CMD-0002.
- `OpError` MUST always include the wire key `kind`.
- `OpError` MUST always include the wire key `code`.
- `OpError` MUST always include the wire key `message`.
- `OpError` MUST always include the wire key `details`.
- `OpError` MUST always include the wire key `suggested_action`.
- `OpError` MUST use `sc_command::ErrorKind` for `kind`.
- `sc_command::ErrorKind` MUST be a public enum.
- `sc-command` MUST export `sc_command::ErrorKind` from its crate root.
- The HTTP status MUST be derived from the `kind` of `OpError`.
- `OpError` MUST use `sc_observability_types::ErrorCode` for `code`.
- `OpError` MUST use `String` for `message`.
- `OpError` MUST use `Option<serde_json::Value>` for `details`.
- When the Rust field is empty, `OpError` MUST serialise `details` as JSON `null`.
- `OpError` MUST use the Rust field `remediation: Option<sc_observability_types::Remediation>` for `suggested_action`.
- When the Rust field is empty, `OpError` MUST serialise `suggested_action` as JSON `null`.
- `OpError` MUST serialise a non-null `suggested_action` as a JSON string.

**MUST statements:**

- `OpError` MUST implement `serde::Serialize`.
- `OpError` MUST implement `serde::Deserialize`.
- `OpError` MUST implement `Debug`.
- `OpError` MUST implement `Clone`.
- `OpError` MUST implement `PartialEq`.
- `OpError` MUST implement `Display`.
- `ErrorKind` MUST implement `serde::Serialize`.
- `ErrorKind` MUST implement `serde::Deserialize`.
- `ErrorKind` MUST implement `Debug`.
- `ErrorKind` MUST implement `Clone`.
- `ErrorKind` MUST implement `PartialEq`.
- `ErrorKind` MUST implement `Display`.
- `OpError` MUST implement `std::error::Error`.
- `Display` for `OpError` MUST be `{code}: {message}`.
- `Display` for `ErrorKind` MUST be its wire spelling.

**MUST NOT statements:**

- `OpError` MUST NOT have a `From<anyhow::Error>` implementation.
- `OpError` MUST NOT have a constructor from `Box<dyn Error>`.

**MUST statements:**

- `code` MUST be the type `ErrorCode` from the published crate
  `sc-observability-types` at temporary exact `=1.5.0` under ADR-RUN-0017.

**MUST NOT statements:**

- `sc-command` MUST NOT define its own
  error-code type.

  `ErrorCode` is a newtype over a string and serialises as a
  JSON string, so `code` appears on the wire as, for example,
  `"DAEMON.NOT_RUNNING"`.

**MUST statements:**

- When a suggestion is supplied, `suggested_action` MUST serialise as a JSON
  string equal to the text supplied: an `OpError` built with the suggestion
  `run my-app daemon start` serialises with
  `"suggested_action": "run my-app daemon start"`.

**MUST NOT statements:**

- It MUST NOT serialise as a
  JSON object.

  (The design's only example shows a plain string.)

**MUST NOT statements:**

- `sc-command` MUST NOT define a parallel remediation type.

**MUST statements:**

- If `OpError`
  carries, or is built from, structured remediation, that structure MUST be
  `sc_observability_types::Remediation` or
  `sc_observability_types::RecoverableSteps`.

**MUST statements:**

- Whatever type is chosen for `details` MUST be able to hold arbitrary JSON.
- Whatever type is chosen for `details` MUST return arbitrary JSON unchanged when re-serialised.
- Serialising `Remediation::NotRecoverable` is the one projection that inserts `justification` into the wire `details` value.
- `ErrorKind` variants, their wire spellings and their HTTP statuses are those in this table:

  | wire spelling | HTTP status |
  |---|---|
  | `invalid_input` | 400 |
  | `not_found` | 404 |
  | `conflict` | 409 |
  | `unavailable` | 503 |
  | `internal` | 500 |

- The `ErrorKind` enum is `#[non_exhaustive]`.
- An unrecognised `kind` string fails deserialization.
- The HTTP status mapping lives in `ErrorKind::http_status_code` only.
- `Remediation::Recoverable` serialises as a JSON string equal to the first recovery step when that step is non-empty.
- Later recovery steps are not on the wire.
- An empty step list serialises `suggested_action` as JSON `null`, never as `""`.
- An empty first step serialises `suggested_action` as JSON `null`, never as `""`.
- `Remediation::NotRecoverable` serialises `suggested_action` as JSON `null`, never as `""`.
- A not-recoverable justification is copied into wire `details` under `justification`.
- A not-recoverable justification is not an instruction on `suggested_action`.
- Deserialising a non-empty `suggested_action` string builds a one-step `Recoverable`.
- Deserialising `suggested_action` as `null` or `""` builds `None`.
- Multi-step lists do not round-trip as the same Rust value.
- `NotRecoverable` does not round-trip as the same Rust value.
- The tagged `Remediation` object is not the wire form.
- `OpError` does not convert to or from `sc_observability_types::Diagnostic`.
- `ErrorKind` is defined in `sc-command`.
- `OpError::from_transport_strings` maps the plain strings `code`, `endpoint`, `cause`, and `suggested_action` into `OpError`.
- `OpError::from_transport_strings` maps the strings without a dependency on `sc-transport`.
- In `OpError::from_transport_strings`, the code `DAEMON.NOT_RUNNING` selects `ErrorKind::Unavailable`.
- In `OpError::from_transport_strings`, the code `DAEMON.NOT_RUNNING` selects the message `the daemon is not running`.
- In `OpError::from_transport_strings`, any other code selects `ErrorKind::Internal`.
- In `OpError::from_transport_strings`, any other code selects the message `transport failure {code} at {endpoint}: {cause}`.
- In `OpError::from_transport_strings`, `suggested_action` is the caller's already-rendered recovery text.
- In `OpError::from_transport_strings`, `None`, or text that is empty after trimming, leaves remediation unset.
- The crate does not emit a placeholder application name.
- In `OpError::from_transport_strings`, `endpoint` is stored in `details`.
- In `OpError::from_transport_strings`, `cause` is stored in `details`.

### Rationale

The original tested minimum of `sc-observability-types` was caret 1.5.0.

[REQ-CMD-0006](requirements.md) depends on `details` returning arbitrary JSON unchanged when re-serialised.

The serde traits are required because the CLI parses errors it receives from the daemon. The comparison traits are decided in this document; the round-trip tests need them, and `sc_observability_types::ErrorCode` already implements them. `Display` and `std::error::Error` let a consumer use `?` without a local wrapper.

Context: the bridge dependency requirement is temporary exact `=1.5.0` under ADR-RUN-0017, owned by [NFR-CMD-0002](requirements.md). `sc-observability-types` 1.5.0 has no `ErrorKind`, `OpError`, nor `suggested_action`.

REQ-CMD-0002 owns which `OpError` keys are present on the wire; other items refer to "the keys defined by REQ-CMD-0002". `kind` is the coarse error category, and this document decides the type name `ErrorKind`. `code` is the stable machine-readable code that automation branches on, for example `DAEMON.NOT_RUNNING`. `message` is the human-readable summary. `details` is structured machine-readable context. `suggested_action` is the wire name for remediation.

`OpError` is the error half of the response envelope `Envelope<T>` ([REQ-CMD-0001](requirements.md)) and the error type service functions return in `Result<T, OpError>`. A generated project's `service` crate therefore uses `sc-command` with default features; the generated workspace's crate graph, including how `service` and `daemon` obtain `sc-command`, is owned by [REQ-RUN-0301](../requirements.md).

`code` is what automation branches on. `suggested_action` is what lets an
agent recover without a human. `kind` lets the REST edge pick an HTTP status
without parsing codes. Taking the code type, and any structured remediation,
from `sc-observability-types`, the crate the SC logging stack already uses
for them, keeps an error code identical in an API response and in the log
line about the same failure, with one definition to maintain.
`suggested_action` is a plain string on the wire because that is the form
the CLI's `DAEMON.NOT_RUNNING` error is specified in
([REQ-RUN-0202](../requirements.md)) and the simplest form for an agent to
act on.

### Success Criteria

1. A unit test constructs an `OpError` with all five fields set (`details`
   holding at least one entry, and the suggestion
   `run my-app daemon start`), serialises it with `serde_json::to_value`,
   and asserts the
   object has exactly the keys `kind`, `code`, `message`, `details`,
   `suggested_action`, and that `suggested_action` is the JSON string
   `"run my-app daemon start"`.
2. The same test asserts `code` serialises as a JSON string equal to the
   code given at construction (use `DAEMON.NOT_RUNNING`) and `message` as a
   JSON string.
3. A round-trip test serialises that `OpError` to a string, deserialises it
   as `OpError`, and asserts equality with the original.
4. A compile-time check in a test assigns `err.code` (or the value returned
   by its accessor) to a binding of type
   `sc_observability_types::ErrorCode`.
5. Inspection of `crates/sc-command/Cargo.toml`: `sc-observability-types`
   is listed under `[dependencies]` and is not `optional`.
6. Inspection of `crates/sc-command/src`: no type defined there duplicates
   `ErrorCode`, `Remediation` or `RecoverableSteps`.
7. A unit test constructs an `OpError` with no details and no suggestion,
   serialises it, and asserts: the keys `kind`, `code` and `message` are
   present; every key of the object is one of the five names; `details` is
   JSON `null`; `suggested_action` is JSON `null`.
8. A compile-time check in a test requires
   `OpError: Debug + Clone + PartialEq + Display + std::error::Error` and
   `ErrorKind: Debug + Clone + PartialEq + Display`.

---

## REQ-CMD-0003: `From<Result<T, OpError>>` for `Envelope<T>`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**Definitions**

`Envelope<T>` is the response envelope with JSON keys `version`, `ok`, `data`, `error` ([REQ-CMD-0001](requirements.md)); `OpError` is the typed error ([REQ-CMD-0002](requirements.md)).

**MUST statements:**

- The crate `sc-command` MUST provide, with default features, the
  implementation

  ```rust
  impl<T> From<Result<T, OpError>> for Envelope<T>
  ```

**MUST statements:**

- For input `Ok(value)`, the conversion MUST produce an envelope whose `ok` is `true`.
- For input `Ok(value)`, the conversion MUST produce an envelope whose `data` is `value`.
- For input `Ok(value)`, the conversion MUST produce an envelope whose `error` is null.
- For input `Err(op_error)`, the conversion MUST produce an envelope whose `ok` is `false`.
- For input `Err(op_error)`, the conversion MUST produce an envelope whose `data` is null.
- For input `Err(op_error)`, the conversion MUST produce an envelope whose `error` is `op_error`.

**MUST statements:**

- In both cases `version` MUST be the crate's single envelope contract version.

**MUST NOT statements:**

- The conversion MUST NOT take `version` from the caller.

**MUST NOT statements:**

- The implementation MUST NOT require any trait bound on `T`.
- The conversion MUST NOT alter `value`.
- The conversion MUST NOT alter `op_error`.

### Rationale

The conversion lets a service result convert with `.into()`.
Service functions in a generated project return `Result<T, OpError>`. With
this conversion an axum handler whose return type is `Envelope<Widget>` has a
one-line body, `service::create_widget(&s, input).await.into()`, and no
project writes its own success-or-failure wrapping code.

### Success Criteria

1. A unit test converts `Ok::<Sample, OpError>(sample)` with `.into()` into
   `Envelope<Sample>`, serialises it, and asserts `ok` is `true`, `data`
   equals the serialised `sample`, and `error` is JSON `null`.
2. A unit test converts `Err::<Sample, OpError>(op_error)` with `.into()`,
   serialises it, and asserts `ok` is `false`, `data` is JSON `null`, and
   `error` equals the serialised `op_error`.
3. A unit test asserts the `version` value is the same in the two envelopes
   above.
4. A test compiles `let _: Envelope<NotSerialize> = Ok(NotSerialize).into();`
   where `NotSerialize` implements no serde trait, proving the conversion
   has no bound on `T`.
5. `cargo test -p sc-command` (default features, without `server`) runs
   these tests and exits 0.

---

## REQ-CMD-0004: axum `IntoResponse` for `Envelope<T>` (`server` feature)

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

When the cargo feature `server` of `sc-command` is enabled, the crate MUST
provide

```rust
impl<T: serde::Serialize> axum::response::IntoResponse for Envelope<T>
```

so that an axum 0.8 handler can declare `Envelope<T>` as its return type.
`Envelope<T>` is the response envelope with JSON keys `version`, `ok`,
`data`, `error` ([REQ-CMD-0001](requirements.md)).

The response body MUST be the envelope serialised as JSON, identical as a
JSON value to `serde_json::to_value(&envelope)`. The response MUST carry the
header `Content-Type: application/json`.

The HTTP status MUST be chosen as follows. This rule is decided in this
document; the design specifies that the conversion exists and does not
specify the mapping.

| Envelope | HTTP status |
|---|---|
| success case (`ok` is `true`) | `200 OK` |
| failure, `ErrorKind::InvalidInput` | `400 Bad Request` (caller error) |
| failure, `ErrorKind::NotFound` | `404 Not Found` (caller error) |
| failure, `ErrorKind::Conflict` | `409 Conflict` (caller error) |
| failure, `ErrorKind::Unavailable` | `503 Service Unavailable` (internal error) |
| failure, `ErrorKind::Internal` | `500 Internal Server Error` (internal error) |

`error.kind` is the `ErrorKind` field of `OpError`
([REQ-CMD-0002](requirements.md)). The status MUST be a pure function of
`kind`: two errors with the same `kind` get the same status whatever their
`code`. The first three kinds are caller errors. `Unavailable` and
`Internal` are internal errors.

When serialising `T` fails, `into_response` MUST return HTTP 500 with a JSON
envelope whose `error.code` is `ENVELOPE.SERIALIZATION`. It MUST NOT panic
([NFR-CMD-0003](requirements.md)).

When the `server` feature is disabled this implementation MUST NOT exist and
the crate MUST NOT reference axum.

### Rationale

REST clients, proxies and monitoring that look only at the HTTP status still
behave sensibly (retries on 5xx, no retries on 4xx), while the envelope in
the body stays the source of truth for agents. Putting the mapping in one
crate means every SC daemon maps the same error kind to the same status.

### Success Criteria

1. A test compiled with `--features server` calls `.into_response()` on a
   success envelope and asserts: status is `200`; the `content-type` header
   is `application/json`; the body, parsed as JSON, equals
   `serde_json::to_value` of the same envelope.
2. For every `ErrorKind` variant, a test builds a failure envelope with
   that kind, calls `.into_response()`, and asserts: the status equals the
   entry for that kind in the per-kind table; the body, parsed as JSON,
   equals `serde_json::to_value` of the envelope and has `ok` equal to
   `false`. The test iterates over all variants so that adding a variant
   without a table entry fails.
3. A test asserts every caller-error kind yields a status in `400..=499`
   and every internal-error kind a status in `500..=599`.
4. `cargo test -p sc-command --features server` exits 0.
5. `cargo build -p sc-command` (default features) exits 0, and
   `grep -rn "axum" crates/sc-command/src` shows every occurrence is inside
   an item or module gated by `#[cfg(feature = "server")]`.

---

## REQ-CMD-0005: `into_mcp()` to rmcp `CallToolResult` (`server` feature)

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- When the cargo feature `server` of `sc-command` is enabled, the crate MUST
  export a public extension trait `sc_command::IntoMcp` with one method,
  implemented for `Result<T, OpError>` where `T: serde::Serialize`:

  ```rust
  pub trait IntoMcp {
      fn into_mcp(self) -> Result<CallToolResult, McpError>;
  }
  ```

  `CallToolResult` is `rmcp::model::CallToolResult` from rmcp **3.9.0**, the frozen Phase C identity (ADR-RUN-0203, update 2026-11-22). `McpError`
  is `rmcp::ErrorData`, which tool handlers import under that name and which
  `sc-command` re-exports as `sc_command::McpError`. The error flag is
  `is_error`. A tool declared `-> Result<CallToolResult, McpError>` can return
  `into_mcp()` directly. The trait name `IntoMcp` is decided in this document;
  the design fixes only the method name `into_mcp()` and its use on a
  `Result<T, OpError>`.

  `IntoMcp` is sealed by a private supertrait and also requires `Sized`. The
  only implementation is `Result<T, OpError>`. `into_mcp` takes `self` by
  value. Dispatch is static. `dyn IntoMcp` is not a supported API. A downstream
  crate can call the method and cannot implement the trait.

  The error type of this signature is rmcp's, not an error enum of
  `sc-command`, because rmcp dictates the signature of a `#[tool]` function.
  This is the recorded exception to the repository rule that a fallible public
  function returns the crate's own typed error enum
  ([NFR-RUN-0009](../requirements.md), restated for this crate in
  [NFR-CMD-0003](requirements.md)).

**MUST statements:**

- `into_mcp()` MUST first form the same envelope that `Envelope::<T>::from(result)` produces (JSON keys `version`, `ok`, `data`, `error`; [REQ-CMD-0001](requirements.md) and [REQ-CMD-0003](requirements.md)).
- When serialising the envelope succeeds, `into_mcp()` MUST return `Ok(CallToolResult)`.
- For `Ok(value)`, `into_mcp()` MUST place the success envelope as JSON in the content of the returned `CallToolResult`.
- For `Err(op_error)`, `into_mcp()` MUST place the failure envelope as JSON in the content of the returned `CallToolResult`.
- For `Ok(value)`, `into_mcp()` MUST return a `CallToolResult` whose `is_error` is other than `Some(true)` when it returns `Ok(CallToolResult)`.
- For `Err(op_error)`, `into_mcp()` MUST return a `CallToolResult` whose `is_error` is `Some(true)` when it returns `Ok(CallToolResult)`.

**MUST NOT statements:**

- An `OpError` from the service MUST NOT be turned into `Err(McpError)`.

**MUST statements:**

- The envelope JSON delivered through MCP MUST equal, as a JSON value, the body the axum conversion produces for the same `Result<T, OpError>` ([REQ-CMD-0004](requirements.md)).
- The envelope delivered through MCP MUST be carried as one text content item holding the JSON string.
- The envelope delivered through MCP MUST be carried as `structured_content`.
- For a success envelope delivered through MCP, `into_mcp()` MUST use `CallToolResult::structured`.
- For a success envelope delivered through MCP, `into_mcp()` MUST return a `CallToolResult` whose `is_error` is `Some(false)`.
- For a failure envelope delivered through MCP, `into_mcp()` MUST use `CallToolResult::structured_error`.
- For a failure envelope delivered through MCP, `into_mcp()` MUST return a `CallToolResult` whose `is_error` is `Some(true)`.

- When `into_mcp()` returns `Err(McpError)`, the error MUST be `ErrorData::internal_error`.
- When `into_mcp()` returns `Err(McpError)`, the error data MUST carry the code `ENVELOPE.SERIALIZATION`.

**MUST NOT statements:**

- `into_mcp()` MUST NOT return `Err(McpError)` unless serialising the envelope fails.
- An `OpError` MUST NOT itself be the `Err(McpError)` returned by `into_mcp()`.
- `into_mcp()` MUST NOT panic ([NFR-CMD-0003](requirements.md)).

**MUST NOT statements:**

- When the `server` feature is disabled, the trait MUST NOT exist.
- When the `server` feature is disabled, the crate MUST NOT reference rmcp.

### Rationale

Setting `is_error` to `Some(true)` exactly when the envelope's `ok` is `false` is decided in this document.

An MCP protocol error would hide the envelope from the client.

An rmcp tool body in a generated project is one line,
`service::create_widget(&self.stores, input).await.into_mcp()`, mirroring the
one-line axum handler. An MCP client then sees exactly the envelope a REST
client sees, which the product requires of every surface
([REQ-RUN-0203](../requirements.md)), and MCP hosts that look only at
`is_error` still learn that the call failed.

### Success Criteria

In criteria 1 to 3, "the envelope JSON extracted from the `CallToolResult`"
means the JSON value in `structured_content`. The text content item holds
the same JSON as a string.

1. A test compiled with `--features server` calls
   `Ok::<Sample, OpError>(sample).into_mcp()` and asserts: the result is
   `Ok`; `is_error` is `None` or `Some(false)`; the envelope JSON extracted
   from the `CallToolResult` content has `ok` equal to `true` and `data`
   equal to the serialised `sample`.
2. A test calls `Err::<Sample, OpError>(op_error).into_mcp()` and asserts:
   the result is `Ok`; `is_error` is `Some(true)`; the extracted envelope
   JSON has `ok` equal to `false`, `data` equal to `null`, and `error` equal
   to the serialised `op_error`.
3. For the success input and for the failure input, a test asserts the
   envelope JSON extracted from the `CallToolResult` equals, as a
   `serde_json::Value`, the parsed body of
   `Envelope::from(same_result).into_response()`.
4. The tests import `CallToolResult` and the error type from the `rmcp`
   crate itself, not local stand-ins.
5. `cargo test -p sc-command --features server` exits 0, and
   `grep -rn "rmcp" crates/sc-command/src` shows every occurrence is inside
   an item or module gated by `#[cfg(feature = "server")]`.

---

## REQ-CMD-0006: `Envelope` JSON round-trip is lossless for CLI `--json`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Deserialising a JSON response envelope into `sc_command::Envelope<T>` and
serialising that value again MUST produce a JSON value equal to the input.
Equality means `serde_json::Value` equality: same keys, same values, same
`null`s; key order and whitespace are not compared. The envelope is the
object with keys `version`, `ok`, `data`, `error`
([REQ-CMD-0001](requirements.md)).

This MUST hold for `T = serde_json::Value` with arbitrary JSON inside `data`,
including fields the CLI has no struct for.

This MUST hold for arbitrary JSON inside `error.details`, whatever `T` is.
`details` is the structured-context field of `OpError`
([REQ-CMD-0002](requirements.md)); its type MUST therefore preserve
arbitrary JSON.

A key whose value is `null` in the input (`error` in the success case,
`data` in the failure case) MUST be present with the value `null` in the
output; it MUST NOT be dropped.

The `version` value in the output MUST be the value read from the input, not
the version constant of the `sc-command` build doing the printing.

This requirement does not cover a typed `T` that ignores unknown fields:
deserialising into `Envelope<Widget>` legitimately drops fields `Widget`
does not declare. A CLI that must print the response unchanged deserialises
into `Envelope<serde_json::Value>`.

### Rationale

A CLI's `--json` flag prints the envelope it received from the daemon
unchanged. If the round-trip through `Envelope` lost or rewrote anything, the
CLI's output would differ from the API's for the same call, and an agent
could not treat the two as interchangeable. The risk is greatest when the
daemon is newer than the CLI and sends payload fields the CLI does not
know. Those fields are inside `data` and `details`. An unknown key of the
envelope object or of the error object is rejected by
[REQ-CMD-0001](requirements.md). Adding such a key is a new contract.

### Success Criteria

1. `crates/sc-command/tests/` contains a JSON fixture of a success envelope
   as a daemon would send it, whose `data` object includes at least one
   nested object and one array. A test parses the fixture to a
   `serde_json::Value`, deserialises that into
   `Envelope<serde_json::Value>`, serialises it with `serde_json::to_value`,
   and asserts the result equals the parsed fixture.
2. The same directory contains a JSON fixture of a failure envelope whose
   `error.details` holds nested JSON not modelled by any `sc-command` type.
   The same test procedure asserts equality.
3. The failure-fixture test is repeated with `T` set to a typed struct
   (`Envelope<Sample>`) and asserts `error.details` in the output equals
   `error.details` in the fixture.
4. A test asserts that the output for the success fixture contains the key
   `error` with value `null`, and the output for the failure fixture
   contains the key `data` with value `null`.
5. A test feeds an envelope whose `version` differs from the crate's own
   version value and asserts the output `version` equals the input
   `version`.

---

## NFR-CMD-0001: `sc-command` links axum and rmcp only behind `server`

Phase C frozen amendment: use only the `~3.9` RMCP
minor-series allowlist below with ADR-RUN-0203's exact probe-selected series,
alongside REQ-CMD-0005's nominal identity amendment. C-3 consumes that frozen
matrix. All optional/server/defaults-off gating and remaining dependency,
conversion and error restrictions remain binding; this does not permit
server dependencies in a CLI's isolated normal graph.

The same c-1 contract also adds independent optional
`schema = ["dep:schemars", "dep:utoipa"]`, with compatible identities frozen
by ADR-RUN-0203. Schema-only adds those schema dependencies to the otherwise
unchanged default allowlist; schema+server uses the union of the two explicit
feature allowlists. Neither schema nor server enables the other or enters
defaults. C-1 owns compileable owner-local JsonSchema/ToSchema implementations
for Envelope<T>, OpError and ErrorKind in the narrow declaration modules before
c-3's later migration. Envelope's custom four-field wire representation and
OpError's five fields require schemas matching existing serialization exactly,
not a derive over internal enum variants. Foreign ErrorCode is represented by
its canonical serialized leaf shape inside the owned schema, without orphan
impls or duplicate error models. REQ-CMD-0001/0002 wire behavior is unchanged.

2026-10-31 amendment: ADR-RUN-0017 adds an unconditional neutral
`observability` contract module and non-default `test-util = []` doubles using
only std. Neither activates server/axum/rmcp. The exact types pin is temporary;
no third-party dependency is added.

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**Definitions**

`Envelope<T>` is the generic response type. `OpError` is the typed error held by a failed envelope, `ErrorKind` is the enum for its coarse error category, and `details` is its optional structured context of type `serde_json::Value`. `From<Result<T, OpError>> for Envelope<T>` converts a service result into a success or failure envelope. Direct non-dev dependencies are the first-level dependencies in Cargo's normal dependency graph. The frozen resolved identity is the exact `rmcp` version selected in the Phase C matrix in ADR-RUN-0203. ADR-RUN-0017 is the initial release observability shim that temporarily pins `sc-observability-types`.

`impl IntoResponse for Envelope<T>` is the implementation of axum's `IntoResponse` trait that converts an `Envelope<T>` to an HTTP response. `IntoMcp::into_mcp` is the method that converts `Result<T, OpError>` to a Model Context Protocol (MCP) tool result carrying the envelope as JSON.

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be declared `optional = true`.
- In `crates/sc-command/Cargo.toml` the dependency `rmcp` MUST be declared `optional = true`.

**MUST statements:**

- They MUST be enabled only by a cargo feature
  named `server`.

**MUST NOT statements:**

- The `server` feature MUST NOT be in the `default` feature
  list.

**MUST statements:**

- With default features the crate MUST compile.
- With default features the crate MUST provide `Envelope<T>`.
- With default features the crate MUST provide `OpError`.
- With default features the crate MUST provide `ErrorKind`.
- With default features the crate MUST provide `From<Result<T, OpError>> for Envelope<T>`.
- With default features the crate's direct non-dev dependencies MUST be `serde`,
  `serde_json`, and `sc-observability-types` at temporary exact `=1.5.0` (ADR-RUN-0017).
- With `--features server` the direct non-dev dependencies MUST be those plus
  `axum` 0.8.9 and `rmcp` `~3.9` (frozen resolved identity 3.9.0), and nothing else.
- `axum` MUST be declared with `default-features = false`.

  This item is the owner of the list of third-party crates `sc-command` may
  depend on. The repository-level boundary table
  ([REQ-RUN-0005](../requirements.md)) refers to this item for that list and
  owns only the workspace-internal and forbidden edges, which are restated for
  this crate in [NFR-CMD-0002](requirements.md).

**MUST statements:**

- With `--features server` the crate MUST additionally provide `impl IntoResponse for Envelope<T>`.
- With `--features server` the crate MUST additionally provide the `IntoMcp::into_mcp` conversion.

**MUST statements:**

- Every `use`, type or function that names axum or rmcp MUST be inside code
  gated by `#[cfg(feature = "server")]`.

  Dev-dependencies are outside this rule: tests of the `server` feature may
  use axum and rmcp.

### Rationale

`serde_json` is required because `details` holds arbitrary JSON.

A CLI built on these crates uses `sc-command` to parse and print envelopes,
and a CLI binary must link none of axum, rmcp or sqlx
([NFR-RUN-0001](../requirements.md)): linking the daemon's server stack
would multiply the CLI's build time and binary size. Gating the two
server-side conversions behind a feature that is off by default lets the
daemon and the CLI share one crate.

### Success Criteria

1. `cargo tree -p sc-command -e normal --prefix none` (default features)
   prints no line beginning with `axum ` or `rmcp `.
2. `cargo tree -p sc-command -e normal --prefix none --features server`
   prints a line beginning with `axum ` and a line beginning with `rmcp `.
3. `cargo test -p sc-command` exits 0.
4. `cargo test -p sc-command --features server` exits 0.
5. Inspection of `crates/sc-command/Cargo.toml`: `axum` and `rmcp` each
   have `optional = true`; `[features]` has a `server` entry enabling both;
   `default` does not list `server`.
6. CI runs the commands in criteria 3 and 4 through the `just test` recipe,
   which runs both of them ([REQ-RUN-0004](../requirements.md)); CI does not
   call cargo directly.
7. `cargo tree -p sc-command -e normal --depth 1 --prefix none` (default
   features) prints, below the `sc-command` root line, exactly one line
   beginning with `serde `, one beginning with `serde_json `, and one
   beginning with `sc-observability-types `, and no other line. The
   `sc-observability-types ` line is version 1.5.0.
8. The same command with `--features server` prints the lines of criterion
   7 plus exactly one line beginning with `axum ` and one beginning with
   `rmcp `, and no other line.

---

## NFR-CMD-0002: `sc-command` dependency boundary

2026-10-31 amendment: command remains a sibling-free leaf; its sole
additional dependent is temporarily cron for the observability port with
defaults off/no features. Full-runtime/OTLP exclusions cover normal/build
transitive identities for every production feature, not just direct normal edges.

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST NOT statements:**

- `sc-command` MUST NOT depend on any other crate of this workspace:
  `sc-config`, `sc-transport` or `sc-runtime`.

**MUST statements:**

- `sc-command` MUST depend on the published crate `sc-observability-types`
  at exact `=1.5.0` during the [ADR-RUN-0017 bridge](../architecture.md#adr-run-0017-initial-release-observability-shim) (the initial release observability shim); remove this temporary pin
  when the actual upstream capability is consumed.

**MUST NOT statements:**

- `sc-command` MUST NOT depend, directly or transitively, on the crate
  `sc-observability` (the logging runtime).
- `sc-command` MUST NOT depend, directly or transitively, on the crate
  `sc-observability-otlp` (the OpenTelemetry export crate).

  These rules apply to every feature combination, including `server`.

### Rationale

Context: `cargo tree` enforces the logging crates and the sibling crates. `sc-observability-types` is an allowed dependency and is not a forbidden edge. sc-lint 0.8.0 rejects a forbidden edge whose target is not a workspace member, so `forbidden_edges` does not name `sc-observability` or `sc-observability-otlp`. `sc-config`, `sc-transport`, `sc-runtime`, and `sc-runtime-db-sqlite` are workspace members, so `boundaries/sc-command/sc-command.toml` lists those edges under `forbidden_edges` ([REQ-RUN-0005](../requirements.md)). Cargo.toml inspection and `cargo tree` still enforce the sibling edges. `allowed_dependents` is temporarily `sc-runtime` plus `sc-cron` under ADR-RUN-0017; command remains a leaf. The third-party crates `sc-command` may depend on are listed in [NFR-CMD-0001](requirements.md). `sc-lint lint sc-boundary` checks inter-crate edges and the public facade list only; it has no cargo-feature key, so the feature-conditional dependencies on axum and rmcp are checked with `cargo tree`.

Each library crate in this repository is an independent deliverable,
published to crates.io and usable without the others
([REQ-RUN-0002](../requirements.md)); an edge to a sibling crate would force
every user of the envelope to take that sibling too. The three standalone
crates have no edges among them and only `sc-runtime` knows the others
([ADR-RUN-0003](../architecture.md)). Observability is initialised directly
by each project and is not wrapped by these crates; the single permitted
observability dependency is the types-only crate, because the envelope's
error code and remediation types are defined there
([ADR-RUN-0004](../architecture.md)).

### Success Criteria

1. Inspection of `crates/sc-command/Cargo.toml`: none of `sc-config`,
   `sc-transport`, `sc-runtime`, `sc-observability`,
   `sc-observability-otlp` appears in `[dependencies]`,
   `[dev-dependencies]` or `[build-dependencies]`;
   `sc-observability-types` appears in `[dependencies]`.
2. `cargo tree -p sc-command -e normal --prefix none` (default features)
   prints no line beginning with `sc-config `, `sc-transport `,
   `sc-runtime `, `sc-observability ` or `sc-observability-otlp ` (each name
   followed by a space, so that `sc-observability-types` and the repository
   path do not match), and prints a line beginning with
   `sc-observability-types `.
3. `cargo tree -p sc-command -e normal --prefix none --features server`
   gives the same result as criterion 2.
4. This sprint's boundary check is `sc-lint lint sc-boundary --root .` on
   `boundaries/sc-command/sc-command.toml`.

---

## NFR-CMD-0003: `sc-command` never panics; `into_mcp` error exception

2026-10-31 explicit exception: ADR-RUN-0017 allows only the fixed
`ServiceName::new("noop")` invariant under exact inspected types 1.5.0,
never caller/environment data. `CanonicalLog::emit` returns canonical foreign
EventError. The rest of this panic/error rule remains in force; moving an
existing expect into command without this amendment would violate it.

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

No public function, method or trait implementation of `sc-command` may panic
on any caller input. This covers constructors of `Envelope<T>` and
`OpError`, `From<Result<T, OpError>> for Envelope<T>`, the serde
implementations, `IntoResponse::into_response` for `Envelope<T>`, and
`IntoMcp::into_mcp`.

A conversion is `From<Result<T, OpError>> for Envelope<T>`, a serde
implementation, `IntoResponse::into_response` for `Envelope<T>`, or
`IntoMcp::into_mcp`.

**MUST NOT statements:**

- The repository-wide rule is owned by [NFR-RUN-0009](../requirements.md) and
  applies to `crates/sc-command/src` unchanged: non-test code MUST NOT contain
  `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or
  panicking `[]` indexing, reachable from a public function. There is no
  allowance for a commented exception. Test code (`#[cfg(test)]` modules and
  `crates/sc-command/tests/`) is exempt. This item adds only the
  `sc-command`-specific points below.

**MUST statements:**

- A failure inside `IntoResponse::into_response` for `Envelope<T>`, in
  particular a `T` whose `Serialize` implementation returns an error, MUST
  surface as HTTP 500 with code `ENVELOPE.SERIALIZATION`.
- A failure inside `IntoMcp::into_mcp`, in particular a `T` whose `Serialize`
  implementation returns an error, MUST surface as `Err(McpError)`.

### Rationale

Context: The repository's [library error rule (NFR-RUN-0009)](../requirements.md) requires a fallible public function to return `Result<T, E>` where `E` is a typed error enum owned by the crate (`ConfigError`, `TransportError` and `RuntimeError` in the other three crates). It applies to errors a crate itself originates, and it is decided in this document for `sc-command` (the design states it for `sc-config` only). Two `sc-command` signatures are the recorded exception, because a third-party crate dictates them: `sc_command::IntoMcp::into_mcp` returns `Result<CallToolResult, McpError>` with rmcp's `ErrorData` (imported as `McpError`), which is what an rmcp `#[tool]` function must return; and axum's `IntoResponse::into_response` is infallible. `into_mcp` is the only fallible public function this document requires of `sc-command`. v0.1 does not add an `sc-command` error enum. No function required by [REQ-CMD-0001](requirements.md) through [REQ-CMD-0006](requirements.md) originates an error other than through serde or rmcp.

These conversions run inside the request handlers of a long-lived daemon. A
panic there aborts the request, or the whole process under some panic
settings, and the client receives no envelope it can parse. Library errors
in this repository are typed values, not panics
([ADR-RUN-0006](../architecture.md)). The exception for `into_mcp` and
`into_response` is recorded here so that a reviewer applying the typed-enum
rule does not reject the two signatures that rmcp and axum require.

### Success Criteria

1. `grep -rnE '\.unwrap\(|\.expect\(|panic!|unreachable!|todo!|unimplemented!' crates/sc-command/src`
   returns no match outside `#[cfg(test)]` modules other than the fixed
   `ServiceName::new("noop")` `expect` of the 2026-10-31 exception, and no
   other match is excused by a comment.
2. Source review of `crates/sc-command/src` finds no `[...]` indexing on a
   slice, `Vec` or map in non-test code.
3. A test compiled with `--features server` defines a type whose
   `Serialize` implementation always returns an error, wraps it in a
   success envelope, calls `.into_response()`, and completes without
   panicking.
4. A test calls `.into_mcp()` on `Ok(value)` of that same type and
   completes without panicking.
5. Inspection of the public API of `crates/sc-command/src`: apart from the
   `serde::Serialize` and `serde::Deserialize` implementations, whose error
   types serde dictates, the only public function returning a `Result` is
   `IntoMcp::into_mcp`, and its error type is rmcp's `McpError`.
