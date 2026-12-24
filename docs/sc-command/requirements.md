# `sc-command` Requirements

**ID Range:** REQ-CMD-0001 through REQ-CMD-0018; NFR-CMD-0001 through NFR-CMD-0003
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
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
| REQ-CMD-0001 through REQ-CMD-0018 | Requirements | - |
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
required of `OpError` by [REQ-CMD-0007](requirements.md).)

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

## REQ-CMD-0002: Typed error `OpError` and its five wire keys

**Status:** Active  
**Version:** 2.0.0

### Requirement Statement

`OpError` is the error half of the response envelope `Envelope<T>` ([REQ-CMD-0001](requirements.md)) and the error type service functions return in `Result<T, OpError>`. A generated project's `service` crate therefore uses `sc-command` with default features; the generated workspace's crate graph, including how `service` and `daemon` obtain `sc-command`, is owned by [REQ-RUN-0301](../requirements.md).

This item is the owner of which `OpError` keys are present on the wire; other items refer to "the keys defined by REQ-CMD-0002". The keys `kind`, `code`, `message`, `details`, and `suggested_action` are always present. `details` and `suggested_action` are JSON `null` when the Rust field is empty.

| Field | Meaning | Type |
|---|---|---|
| `kind` | coarse error category; the HTTP status is derived from it | `sc_command::ErrorKind`, a public enum exported from the crate root (the type name `ErrorKind` is decided in this document) |
| `code` | stable machine-readable code that automation branches on, for example `DAEMON.NOT_RUNNING` | `sc_observability_types::ErrorCode` ([REQ-CMD-0008](requirements.md)) |
| `message` | human-readable summary | `String` |
| `details` | structured machine-readable context | `Option<Box<serde_json::Value>>` (boxed so `Result<_, OpError>` stays small); JSON `null` when absent ([REQ-CMD-0010](requirements.md)) |
| `suggested_action` | wire name for remediation | Rust field `remediation: Option<sc_observability_types::Remediation>`; on the wire a JSON string, or JSON `null` when absent ([REQ-CMD-0009](requirements.md)) |

The traits `OpError` and `ErrorKind` implement are owned by [REQ-CMD-0007](requirements.md). Availability of `OpError` with default features is owned by [NFR-CMD-0001](requirements.md).

**MUST statements:**

- `sc-command` MUST export the public type `OpError` from its crate root.
- Serialising an `OpError` MUST produce a JSON object whose keys are exactly the `OpError` wire keys.

### Rationale

`code` is what automation branches on. `suggested_action` is what lets an agent recover without a human. `kind` lets the REST edge pick an HTTP status without parsing codes. A fixed key set, always present, lets every consumer read an error without checking which keys exist.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test constructs an `OpError` with all five fields set, serialises it with `serde_json::to_value`, and asserts the object has exactly the keys `kind`, `code`, `message`, `details`, `suggested_action`.
- [ ] A unit test constructs an `OpError` with no details and no suggestion, serialises it, and asserts: the keys `kind`, `code` and `message` are present; every key of the object is one of the five names; `details` is JSON `null`; `suggested_action` is JSON `null`.
- [ ] A test in a crate that depends on `sc-command` with default features names the type `sc_command::OpError`.

### Implementation Notes

`ErrorKind` variants and their wire spellings are `invalid_input`, `not_found`, `conflict`, `unavailable`, and `internal`. The enum is `#[non_exhaustive]`. An unrecognised `kind` string fails deserialization. HTTP status is 400, 404, 409, 503, and 500 in that order, and that mapping lives in `ErrorKind::http_status_code` only. `ErrorKind` is defined in `sc-command`. `sc-observability-types` 1.5.0 has no `ErrorKind`, `OpError`, or `suggested_action`. `OpError` does not convert to or from `sc_observability_types::Diagnostic`.

`OpError::from_transport_strings` maps the plain strings `code`, `endpoint`, `cause`, and `suggested_action` into this type without a dependency on `sc-transport`. The code `DAEMON.NOT_RUNNING` selects `ErrorKind::Unavailable` and the message `the daemon is not running`. Any other code selects `ErrorKind::Internal` and the message `transport failure {code} at {endpoint}: {cause}`. `suggested_action` is the caller's already-rendered recovery text. `None`, or text that is empty after trimming, leaves remediation unset. The crate does not emit a placeholder application name. `endpoint` and `cause` are stored in `details`.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0007
- REQ-CMD-0008
- REQ-CMD-0009
- REQ-CMD-0010

---

## REQ-CMD-0003: `From<Result<T, OpError>>` for `Envelope<T>`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

The crate `sc-command` MUST provide, with default features, the
implementation

```rust
impl<T> From<Result<T, OpError>> for Envelope<T>
```

so that a service result converts with `.into()`. `Envelope<T>` is the
response envelope with JSON keys `version`, `ok`, `data`, `error`
([REQ-CMD-0001](requirements.md)); `OpError` is the typed error
([REQ-CMD-0002](requirements.md)).

The conversion MUST behave as follows:

| Input | Resulting envelope |
|---|---|
| `Ok(value)` | `ok` is `true`, `data` is `value`, `error` is null |
| `Err(op_error)` | `ok` is `false`, `data` is null, `error` is `op_error` |

In both cases `version` MUST be the crate's single envelope contract version
(its type and value are an open item recorded in
[REQ-CMD-0001](requirements.md)); the caller does not supply it.

The implementation MUST NOT require any trait bound on `T`. The conversion
MUST NOT alter `value` or `op_error`.

### Rationale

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
**Version:** 1.0.1  

### Requirement Statement

When the `server` feature is enabled, `sc_command::IntoMcp` is an extension
trait with one method:

```rust
pub trait IntoMcp {
    fn into_mcp(self) -> Result<CallToolResult, McpError>;
}
```

`CallToolResult` is `rmcp::model::CallToolResult` from the rmcp version that ADR-RUN-0203 freezes. `McpError`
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

| Input | Returned value |
|---|---|
| `Ok(value)` | `Ok(CallToolResult)` whose content is the success envelope and whose `is_error` is not `Some(true)` |
| `Err(op_error)` | `Ok(CallToolResult)` whose content is the failure envelope and whose `is_error` is `Some(true)` |

Setting `is_error` to `Some(true)` exactly when the envelope's `ok` is
`false` is decided in this document.

The envelope is carried as both one text content item holding the JSON
string and as `structured_content`. Success uses `CallToolResult::structured`,
so `is_error` is `Some(false)`. Failure uses
`CallToolResult::structured_error`, so `is_error` is `Some(true)`.

`into_mcp()` returns `Err(McpError)` only when serialising the envelope
fails. That error is `ErrorData::internal_error`, and its data carries the
code `ENVELOPE.SERIALIZATION`. An `OpError` is not this `Err`.

**MUST statements:**

- When the `server` feature is enabled, `sc-command` MUST export the trait `sc_command::IntoMcp` as public API.
- The trait `sc_command::IntoMcp` MUST have `into_mcp()` as its only method.
- When the `server` feature is enabled, `sc-command` MUST implement its exported trait `sc_command::IntoMcp` for `Result<T, OpError>` where `T: serde::Serialize`.
- `into_mcp()` MUST first form the same envelope that `Envelope::<T>::from(result)` produces (JSON keys `version`, `ok`, `data`, `error`; [REQ-CMD-0001](requirements.md) and [REQ-CMD-0003](requirements.md)).
- `into_mcp()` MUST place the envelope it formed, as JSON, in the content of the `CallToolResult` it returns.
- The envelope JSON delivered through MCP MUST equal, as a JSON value, the body that the axum `IntoResponse` implementation of `Envelope<T>` ([REQ-CMD-0004](requirements.md)) produces for the same `Result<T, OpError>`.

**MUST NOT statements:**

- An `OpError` from the service MUST NOT be turned into `Err(McpError)`.
- `into_mcp()` MUST NOT panic ([NFR-CMD-0003](requirements.md)).
- When the `server` feature is disabled, the trait `IntoMcp` MUST NOT exist.
- When the `server` feature is disabled, the crate `sc-command` MUST NOT reference rmcp.

### Rationale

An rmcp tool body in a generated project is one line,
`service::create_widget(&self.stores, input).await.into_mcp()`, mirroring the
one-line axum handler. An MCP client then sees exactly the envelope a REST
client sees, which the product requires of every surface
([REQ-RUN-0203](../requirements.md)), and MCP hosts that look only at
`is_error` still learn that the call failed.

An `OpError` is not turned into `Err(McpError)` because an MCP protocol error
would hide the envelope from the client.

The error type of this signature is rmcp's, not an error enum of
`sc-command`, because rmcp dictates the signature of a `#[tool]` function.
This is the recorded exception to the repository rule that a fallible public
function returns the crate's own typed error enum
([NFR-RUN-0009](../requirements.md), restated for this crate in
[NFR-CMD-0003](requirements.md)).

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
6. A doc test compiled with `--features server`, outside the crate, writes
   `use sc_command::IntoMcp;` and calls `into_mcp()` on a
   `Result<T, OpError>` for a serializable `T`; it compiles. The existing
   `IntoMcp` doc test in `crates/sc-command/src/server.rs` is such a test. In the `pub trait IntoMcp` item
   of `crates/sc-command/src`, `into_mcp` is the only `fn`.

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
([REQ-CMD-0010](requirements.md)); its type MUST therefore preserve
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

## REQ-CMD-0007: `OpError` and `ErrorKind` trait implementations

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

The `OpError` trait set is `serde::Serialize`, `serde::Deserialize`, `Debug`, `Clone`, `PartialEq`, `Display` and `std::error::Error`. The `ErrorKind` trait set is `serde::Serialize`, `serde::Deserialize`, `Debug`, `Clone`, `PartialEq` and `Display`.

**MUST statements:**

- `OpError` MUST implement every trait in the `OpError` trait set.
- `ErrorKind` MUST implement every trait in the `ErrorKind` trait set.

### Rationale

The CLI parses errors it receives from the daemon, so both types deserialise as well as serialise. The comparison traits are decided in this document; the round-trip tests need them, and `sc_observability_types::ErrorCode` already implements them. `Display` and `std::error::Error` let a consumer use `?` without a local wrapper.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile-time check in a test requires `OpError: Debug + Clone + PartialEq + Display + std::error::Error + serde::Serialize + serde::de::DeserializeOwned` and `ErrorKind: Debug + Clone + PartialEq + Display + serde::Serialize + serde::de::DeserializeOwned`.
- [ ] A round-trip test serialises an `OpError` with all five fields set to a string, deserialises it as `OpError`, and asserts equality with the original.

### Implementation Notes

`Display` for `OpError` is `{code}: {message}`. `Display` for `ErrorKind` is its wire spelling. There is no `From<anyhow::Error>` and no constructor from `Box<dyn Error>`.

### Related Documents

**Requirements:**

- REQ-CMD-0002

---

## REQ-CMD-0008: `OpError` code type is `ErrorCode` from `sc-observability-types`

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

2026-10-31 amendment: ADR-RUN-0017 temporarily replaces the caret-only types requirement with exact registry `=1.5.0` (the original tested minimum was caret 1.5.0); upstream cleanup removes the pin. The exact pin on `sc-observability-types` is owned by [NFR-CMD-0001](requirements.md) and [NFR-CMD-0002](requirements.md).

**MUST statements:**

- The `code` field of `OpError` MUST have the type `sc_observability_types::ErrorCode`.

**MUST NOT statements:**

- `sc-command` MUST NOT define an error-code type of its own.

### Rationale

Taking the code type from `sc-observability-types`, the crate the SC logging stack already uses for it, keeps an error code identical in an API response and in the log line about the same failure, with one definition to maintain. `ErrorCode` is a newtype over a string and serialises as a JSON string, so `code` appears on the wire as, for example, `"DAEMON.NOT_RUNNING"`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile-time check in a test assigns `err.code` (or the value returned by its accessor) to a binding of type `sc_observability_types::ErrorCode`.
- [ ] A unit test serialises an `OpError` built with the code `DAEMON.NOT_RUNNING` and asserts `code` is the JSON string `"DAEMON.NOT_RUNNING"`.
- [ ] Inspection of `crates/sc-command/Cargo.toml`: `sc-observability-types` is listed under `[dependencies]` and is not `optional`.
- [ ] Inspection of `crates/sc-command/src`: no type defined there duplicates `ErrorCode`.

### Related Documents

**Requirements:**

- REQ-CMD-0002

**Architecture Decisions:**

- ADR-RUN-0017

---

## REQ-CMD-0009: `suggested_action` wire form and remediation types

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- When an `OpError` is built with a suggestion, its serialised `suggested_action` value MUST be a JSON string equal to the suggestion text.
- Structured remediation that `OpError` carries or is built from MUST have the type `sc_observability_types::Remediation` or `sc_observability_types::RecoverableSteps`.

**MUST NOT statements:**

- `suggested_action` MUST NOT serialise as a JSON object.
- `sc-command` MUST NOT define a remediation type of its own.

### Rationale

`suggested_action` is a plain string on the wire because that is the form the CLI's `DAEMON.NOT_RUNNING` error is specified in ([REQ-RUN-0202](../requirements.md)) and the simplest form for an agent to act on; the design's only example shows a plain string. Taking structured remediation from `sc-observability-types` keeps one definition shared with the SC logging stack.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test constructs an `OpError` with the suggestion `run my-app daemon start`, serialises it with `serde_json::to_value`, and asserts `suggested_action` is the JSON string `"run my-app daemon start"`.
- [ ] Inspection of `crates/sc-command/src`: no type defined there duplicates `Remediation` or `RecoverableSteps`.

### Implementation Notes

The Rust field behind wire `suggested_action` is `Option<sc_observability_types::Remediation>`. `None` serialises as JSON `null`. `Remediation::Recoverable` serialises as a JSON string equal to the first recovery step when that step is non-empty. Later steps are not on the wire. An empty step list, an empty first step, and `Remediation::NotRecoverable` serialise `suggested_action` as JSON `null`, never as `""`. A not-recoverable justification is copied into wire `details` under `justification` and is not an instruction on `suggested_action`. Deserialising a non-empty string builds a one-step `Recoverable`. Deserialising `null` or `""` builds `None`. Multi-step lists and `NotRecoverable` do not round-trip as the same Rust value. The tagged `Remediation` object is not the wire form.

### Related Documents

**Requirements:**

- REQ-CMD-0002

---

## REQ-CMD-0010: `OpError` `details` holds arbitrary JSON unchanged

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- Deserialising an `OpError` whose `details` is any JSON value and serialising it again MUST yield a `details` value equal to the original.

### Rationale

[REQ-CMD-0006](requirements.md) depends on this: the CLI's `--json` output must reproduce the daemon's error exactly. Serialising `Remediation::NotRecoverable` is the one projection that inserts `justification` into the wire `details` value.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test deserialises an `OpError` whose `details` is a nested JSON object holding an array, a number, a string, a boolean and `null`, serialises it again, and asserts the `details` value equals the input.

### Related Documents

**Requirements:**

- REQ-CMD-0002
- REQ-CMD-0006

---

## REQ-CMD-0011: MCP App helpers under the `server` feature

**Status:** Active  
**Version:** 1.2.0  

### Requirement Statement

Definitions: An MCP App View is an HTML page that a chat host renders for a tool result, as the MCP Apps specification 2026-01-26 describes. A View URI is the `ui://` URI that names the View.

**MUST statements:**

- With `--features server`, the constant `sc_command::mcp_app::MIME` MUST equal `text/html;profile=mcp-app`.
- With `--features server`, `mcp_app::tool_meta` MUST return a `Meta` that serialises to `{"ui":{"resourceUri":"<View URI>"}}`.
- With `--features server`, `mcp_app::resource` and `mcp_app::contents` MUST return rmcp values that serialise to the shapes the MCP Apps specification 2026-01-26 gives for a View resource and its contents.
- With `--features server`, the `const fn` `mcp_app::ViewUri::new(&'static str) -> Option<ViewUri>` MUST return `Some` only for a string that starts with `ui://` and has at least one character after `ui://`.

### Rationale

A generated app serves a View to a chat host through plain rmcp values. These helpers keep the resource, its MIME type and the tool `_meta.ui.resourceUri` in one crate, so no app writes them (PRD-UI-08: "Helpers live in one crate, not in each app"). They sit under the existing `server` feature, so a CLI's normal graph is unchanged ([NFR-CMD-0001](requirements.md)). `ViewUri::new` is a `const fn` returning `Option` so that a caller binds it in a `const` item and a bad View URI literal is a compile error, not a runtime failure ([NFR-CMD-0003](requirements.md) 1.1.0).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test in `crates/sc-command/tests/mcp_app.rs` (`required-features = ["server"]`) asserts `MIME` equals `text/html;profile=mcp-app`.
- [ ] The same test file serialises `tool_meta`, `resource` and `contents` for one `ViewUri` and asserts each JSON value equals a fixture copied from the MCP Apps specification 2026-01-26.
- [ ] The same test file asserts `ViewUri::new` returns `None` for each of `"https://x"`, `""`, `"ui:/x"` and `"ui://"` (test `view_uri_rejects_invalid`).
- [ ] The `sc-command` crate README contains a `compile_fail` example that binds `ViewUri::new("https://x")` in a `const` item; it fails to compile.
- [ ] `cargo tree -p sc-command -e normal --prefix none` (default features) prints no line beginning with `axum ` or `rmcp `.

### Implementation Notes

Public items, all in the module `mcp_app` (`#[cfg(feature = "server")]`): `MIME`, `ViewUri` (`new`, `as_str`), `resource`, `contents`, `tool_meta` and `capabilities` (the `io.modelcontextprotocol/ui` extension); the requirement for `capabilities` is [REQ-CMD-0014](requirements.md) (split from this record, bead run-phase-j.8.14). They are free functions and one validated newtype over `&'static str`; no macro and no wrapper of an rmcp type. No new feature is added.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- REQ-CMD-0002
- REQ-CMD-0014

---

## REQ-CMD-0014: MCP server capabilities for MCP Apps under the `server` feature

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- With `--features server`, `sc_command::mcp_app::capabilities()` MUST return a `ServerCapabilities` that serialises to `{"tools":{},"resources":{},"extensions":{"io.modelcontextprotocol/ui":{"mimeTypes":["text/html;profile=mcp-app"]}}}`.

### Rationale

A chat host shows a View only when the server advertises tools, resources and the MCP Apps extension with the View MIME type (MCP Apps specification 2026-01-26). One helper builds that value so no app writes it. Split from REQ-CMD-0011 (bead run-phase-j.8.14), which had reached the four-statement limit.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `helpers_match_specification_and_spike_fixtures` in `crates/sc-command/tests/mcp_app.rs` (`required-features = ["server"]`) asserts the JSON of `mcp_app::capabilities()` equals `capabilities` in `tests/fixtures/mcp-app/expected.json`.

### Related Documents

**Requirements:**

- REQ-CMD-0011 (split from REQ-CMD-0011, bead run-phase-j.8.14)
- NFR-CMD-0001

---

## REQ-CMD-0012: Typed operation registration `Ops::add` under the `server` feature

Amended 2026-12-23 in phase-l (architect ruling R6): an operation may carry an operation access mode, published as the MCP tool annotation `readOnlyHint`; an unmarked operation is unchanged.

Amended 2026-12-23 in phase-l (architect ruling, pass 2): an operation whose operation access mode is `read-write` publishes `readOnlyHint` `false`.

Amended 2026-12-24 in phase-l (architect ruling pyr, plan gate run-phase-l.37/.45): the access mode is taken by `Ops::add_with_access`, the sibling of `Ops::add` with an extra `AccessMode` argument; the signature of `Ops::add` is unchanged and it registers no access mode.

**Status:** Active  
**Version:** 2.3.0  
**Last Updated:** 2026-12-24  

### Requirement Statement

Definitions: A surface is one of HTTP and MCP. An operation name is the dotted `&'static str` constant of `api-types` (for example `widget.create`) that names one operation on every surface.

**MUST statements:**

- With `--features server`, `Ops::add::<Req, Resp, _, _>(name, surfaces, handler)` MUST fail to compile when `handler` does not take `Req` and return a future of `Result<Resp, OpError>`.
- With `--features server`, when `Surfaces` enables MCP, `Ops::add_with_access` MUST register the rmcp tool with the annotation `readOnlyHint` set to `true` when its `AccessMode` is `read-only` and to `false` when it is `read-write`.

**MUST NOT statements:**

- `Ops::add` MUST NOT register the operation on a surface that `Surfaces` disables.
- `Ops::add` MUST NOT give the rmcp tool the annotation `readOnlyHint`.

### Rationale

Rand 18 Dec 2026 (issue #432, option 1): "I would prefer build errors." One typed call replaces a hand-written `#[tool]` and a route attribute per operation, and a mismatch between request type, response type and handler fails the build (ANC-008). The default `Surfaces::ALL` gives parity on HTTP and MCP (ANC-021); each surface can be switched off by `Surfaces` (ANC-023) or extended through the library's own value afterwards (ANC-024), so a project can add or remove an item on one surface after `Ops::add`. Handing back library types keeps the rule against wrapper types in [NFR-RUN-0003](../requirements.md). The operation access mode lets an MCP client tell a read-only operation from one that writes, as phase-l script endpoints need (ruling R6, ADR-RUN-0034); leaving an unmarked operation without the annotation keeps every existing operation's published tool unchanged. Publishing `false` for a `read-write` operation, rather than omitting the hint, tells the client the operation writes instead of leaving it unknown (architect ruling, phase-l pass 2).

### Success Criteria

**Acceptance Criteria:**

- [ ] A `compile_fail` doc-test on `Ops::add` passes a handler whose request type differs from `Req`, and another whose response type differs from `Resp`; each fails to compile.
- [ ] The tests `mcp_disabled_leaves_http` and `http_disabled_leaves_mcp` in `crates/sc-command/tests/ops.rs` (`required-features = ["server"]`) each add one operation with one surface disabled and assert that surface holds no such operation and the other surface still holds it.
- [ ] The test `http_and_mcp_envelopes_equal` in the same file calls the registered handler through the HTTP route and through the MCP tool and asserts the two `Envelope` JSON bodies are equal.
- [ ] A test in `crates/sc-command/tests/ops.rs` registers one operation with `Ops::add_with_access` and `AccessMode` `read-only` and asserts its tool in `Built::tools` has `annotations.readOnlyHint` `true`; another registers an operation with `Ops::add` and asserts its tool annotations hold no `readOnlyHint`.
- [ ] A test in `crates/sc-command/tests/ops.rs` registers one operation with `Ops::add_with_access` and `AccessMode` `read-write` and asserts its tool in `Built::tools` has `annotations.readOnlyHint` `false`. Added 2026-12-23 (phase-l).

### Implementation Notes

`Ops` lives in `crates/sc-command/src/ops.rs`. It requires the `schema` types (`utoipa`, `schemars`) and the `utoipa-axum` crate; [NFR-CMD-0001](requirements.md) lists them for `server`. Names come from the `api-types` constants (ANC-029). The CLI binary cannot link the `server` feature ([NFR-RUN-0001](../requirements.md)); the CLI is an HTTP client that derives its commands from the `api-types` request structs and posts to the path of the same name constant (Rand 19 Dec 2026, run-phase-j.4, option C). The edge rule this follows is [ADR-CMD-0002](architecture.md) (REST and MCP edges are conversions, not wrappers).

### Related Documents

**Requirements:**

- REQ-CMD-0004
- REQ-CMD-0005
- REQ-CMD-0015
- REQ-CMD-0016
- REQ-CMD-0017
- REQ-CMD-0018
- NFR-CMD-0001

## REQ-CMD-0017: HTTP registration by `Ops::add`

Amended 2026-12-23 in phase-l (architect ruling R6): an operation with an operation access mode publishes it as the OpenAPI operation extension `x-access-mode`.

Amended 2026-12-24 in phase-l (architect ruling pyr, plan gate run-phase-l.37/.45): the access mode is taken by `Ops::add_with_access`, which registers the route as `Ops::add` does and adds `x-access-mode`; the signature of `Ops::add` is unchanged.

**Status:** Active  
**Version:** 1.2.0  
**Last Updated:** 2026-12-24  

### Requirement Statement

**MUST statements:**

- With `--features server`, when `Surfaces` enables HTTP, `Ops::add` MUST register through utoipa-axum an axum route and utoipa path `POST` at `op_path(name.as_str())` (that is, `POST /ops/<name>`) whose response body is `Envelope<Resp>`.
- `Ops::build` MUST hand back the HTTP surface as a `utoipa_axum::router::OpenApiRouter`.
- With `--features server`, when `Surfaces` enables HTTP, `Ops::add_with_access` MUST give the utoipa path's `POST` operation the extension `x-access-mode` whose value is its `AccessMode` (`read-only` or `read-write`).

**MUST NOT statements:**

- `Ops::add` MUST NOT give the utoipa path's `POST` operation the extension `x-access-mode`.

### Rationale

One typed call replaces a hand-written route attribute per operation, built from `Req`, `Resp` and `name` only, so the route and its OpenAPI path cannot drift apart (ANC-008, ANC-021). `Ops` handing back the library's own router lets a project add or remove a route afterwards (ANC-024) and keeps the rule against wrapper types in [NFR-RUN-0003](../requirements.md). Split from REQ-CMD-0012 (bead run-phase-j.8.14), whose registration statements each joined an HTTP and an MCP part. The `x-access-mode` extension lets an HTTP client read from `api/openapi.json` whether an operation writes (ruling R6, ADR-RUN-0034).

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `all_surfaces_register_widget_create` in `crates/sc-command/tests/ops.rs` (`required-features = ["server"]`) adds one operation with `Surfaces::ALL` and asserts the `OpenApiRouter` document of `Built::http` holds the path `/ops/widget.create` with operation `post` and a `200` response schema `Envelope_<Resp>` (here `Envelope_Widget`).
- [ ] A test in the same file registers one operation with `Ops::add_with_access` and `AccessMode` `read-only` and asserts its `post` operation in the `Built::http` document has the extension `x-access-mode` with value `read-only`, and that an operation registered with `Ops::add` has no `x-access-mode` extension.

### Related Documents

**Requirements:**

- REQ-CMD-0012 (split from REQ-CMD-0012, bead run-phase-j.8.14)
- REQ-CMD-0015

## REQ-CMD-0018: MCP registration by `Ops::add`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- With `--features server`, when `Surfaces` enables MCP, `Ops::add` MUST register an rmcp tool named `tool_name(&name)` (`<name>` with `.` replaced by `_`) whose input schema is the JSON schema of `Req`.
- `Ops::build` MUST hand back the MCP surface as an rmcp `ToolRouter`.

### Rationale

One typed call replaces a hand-written `#[tool]` per operation (ANC-008, ANC-021). Handing back the library's own router lets a project add or remove a tool afterwards (ANC-024) and keeps the rule against wrapper types in [NFR-RUN-0003](../requirements.md). Split from REQ-CMD-0012 (bead run-phase-j.8.14), whose registration statements each joined an HTTP and an MCP part.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `all_surfaces_register_widget_create` in `crates/sc-command/tests/ops.rs` (`required-features = ["server"]`) asserts the tool list of `Built::tools` holds one tool `widget_create` whose input schema has `type` `object`.

### Related Documents

**Requirements:**

- REQ-CMD-0012 (split from REQ-CMD-0012, bead run-phase-j.8.14)
- REQ-CMD-0015

---

## REQ-CMD-0015: Operation names, HTTP paths and MCP tool names

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- `OpName::new(name)` MUST return `Some` only when `name` is two or more nonempty segments joined by `.`, each segment made only of the characters `a`-`z`, `0`-`9` and `_`.
- `op_path(name: &str) -> Option<String>` MUST return `Some` of `/ops/` followed by `name` when `OpName::new` would accept `name`, and `None` for any other `name`.
- `tool_name(&OpName) -> String` MUST return the operation name with each `.` replaced by `_`.
- With `--features server`, `Ops::build` MUST return `Err` with code `OPS.DUPLICATE_NAME` when two added operation names are equal, when one is a dotted prefix of the other, or when their `tool_name` values are equal.

### Rationale

One name gives one HTTP path segment and one MCP tool name, so the same operation is reachable on both surfaces. `op_path` takes `&str` because a caller such as the j-6 `Bridge::call(op: &str)` holds a string rather than an `OpName` (pyr, run-phase-j.1.17). A tool-name collision such as `a.b_c` and `a_b.c` is a duplicate because rmcp would silently overwrite one tool and leave that operation unreachable (decision run-phase-j.1.21; [NFR-CMD-0003](requirements.md) 1.1.0). Split from REQ-CMD-0012 (bead run-phase-j.8.14), which had reached the four-statement limit.

### Success Criteria

**Acceptance Criteria:**

- [ ] The unit test `op_name_rejects_invalid` in `crates/sc-command/src/op_name.rs` asserts `OpName::new` returns `None` for `""`, `"widget"`, `".create"`, `"widget."`, `"widget..create"` and `"Widget.create"`, and `Some` for `"widget_2.create_v1"`.
- [ ] The unit test `op_path_is_one_segment` asserts `op_path` returns `/ops/<name>` for `widget.create`, `widget.v2.get` and `a0._1`, and `op_path_rejects_slash_and_percent` asserts `None` for `widget.get/other` and `widget.get%2Fother`.
- [ ] The test `all_surfaces_register_widget_create` in `crates/sc-command/tests/ops.rs` asserts the tool for `widget.create` is named `widget_create`.
- [ ] The tests `build_rejects_duplicate`, `build_rejects_leaf_prefix` and `build_rejects_tool_name_collision` (`a.b_c` and `a_b.c`) in `crates/sc-command/tests/ops.rs` assert `Ops::build` fails with code `OPS.DUPLICATE_NAME`.

### Related Documents

**Requirements:**

- REQ-CMD-0012 (split from REQ-CMD-0012, bead run-phase-j.8.14)
- NFR-CMD-0003

---

## REQ-CMD-0016: Operation descriptions copied from the request schema

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- With `--features server`, when the JSON schema of `Req` has a `description`, `Ops::add` MUST set the OpenAPI operation `summary` to the first line of that description.
- With `--features server`, when the JSON schema of `Req` has a `description`, `Ops::add` MUST set the OpenAPI operation `description` to the whole of that description.
- With `--features server`, when the JSON schema of `Req` has a `description`, `Ops::add` MUST set the MCP tool description to the whole of that description.

### Rationale

The request type's doc comment is the one place an operation is described, so the OpenAPI document and the MCP tool list show the same text without a second copy (bead run-phase-j.1.17, round-2 item 6). Split from REQ-CMD-0012 (bead run-phase-j.8.14), which had reached the four-statement limit.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `all_surfaces_register_widget_create` in `crates/sc-command/tests/ops.rs` asserts that the operation `summary` is `Creates a widget.`, that the operation `description` is `Creates a widget.\n\nNames must be nonempty.`, and that the tool description equals the operation `description`.

### Related Documents

**Requirements:**

- REQ-CMD-0012 (split from REQ-CMD-0012, bead run-phase-j.8.14)

---

## REQ-CMD-0013: `Envelope` and `OpError` schemas as OpenAPI components

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- With `--features schema`, an OpenAPI document that declares `Envelope<T>` as a response body MUST contain `OpError` and `ErrorKind` as entries of `components.schemas`, and the failure branch of the envelope schema MUST reference `OpError`.
- With `--features schema`, the example `envelope_openapi` MUST print an OpenAPI document whose `components.schemas` holds `Envelope` and `OpError` and whose bytes are the same on every run.

### Rationale

The daemon sends `{version, ok, data, error}` for every response, but today the spec declares the bare payload and inlines the error (issue #435), so a client generated from it is wrong (ANC-003). Registering `OpError` once as a component lets every route's failure response reference one declared error shape. The `envelope_openapi` example is the single source of the TypeScript `Envelope` and `OpError` types of the `sc-runtime-ui` package (ANC-018, ANC-019): the types are generated from sc-command's schema and never written by hand.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test under `--features schema` builds an `OpenApi` document whose one path returns `Envelope<Body>`, and asserts `components.schemas` holds `OpError` and `ErrorKind` and the failure branch's `error` is a `$ref` to `OpError`.
- [ ] A test under `--features schema` serialises a real success `Envelope<Body>` and a real failure `Envelope<Body>` and validates each against the declared `Envelope_Body` schema.
- [ ] `crates/sc-command/tests/envelope_openapi.rs` runs the example's function and asserts its output equals the committed file `packages/sc-runtime-ui/schema/envelope.openapi.json`; the test never writes that file.
- [ ] Two runs of `cargo run -p sc-command --example envelope_openapi --features schema` print identical bytes.

### Implementation Notes

`Envelope::<T>::schemas` (utoipa `ToSchema`) pushes `T` today and not `OpError`; the fix adds `OpError` and `ErrorKind` and changes the failure branch to a reference. The example is `crates/sc-command/examples/envelope_openapi.rs` with `required-features = ["schema"]`. It is outside `src/`, so it is not in sc-command's line count.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0002
- NFR-CMD-0001

---

## NFR-CMD-0001: `sc-command` links axum and rmcp only behind `server`

2026-12-19 amendment (phase-j, A7, REQ-CMD-0012): the `server` feature also enables `schema` and the optional crate `utoipa-axum`, because `Ops::add` builds the utoipa path. It stays out of the default graph.

**Status:** Active  
**Version:** 1.1.0  

### Requirement Statement

Dev-dependencies are outside this rule: tests of the `server` feature may
use axum and rmcp. The default dependency set is `serde`, `serde_json` and
`sc-observability-types`. A server-stack item is a `use`, type or function
that names axum or rmcp.

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be declared `optional = true`.
- In `crates/sc-command/Cargo.toml` the dependency `rmcp` MUST be declared `optional = true`.
- The optional dependency `axum` MUST be enabled only by the `server` feature.
- The optional dependency `rmcp` MUST be enabled only by the `server` feature.
- With default features the crate MUST compile.
- With default features the crate MUST provide the type `Envelope<T>`.
- With default features the crate MUST provide the type `OpError`.
- With default features the crate MUST provide the type `ErrorKind`.
- With default features the crate MUST provide `From<Result<T, OpError>> for Envelope<T>`.
- With default features the crate's direct non-dev dependencies MUST be exactly the default dependency set.
- In `crates/sc-command/Cargo.toml` the dependency `sc-observability-types` MUST be pinned at exact version `=1.5.0` (ADR-RUN-0017).
- With `--features server` the crate's direct non-dev dependencies MUST be exactly the default dependency set plus `axum`, `rmcp`, `utoipa-axum`, `schemars` and `utoipa`.
- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be at version 0.8.9.
- In `crates/sc-command/Cargo.toml` the dependency `rmcp` MUST be at the version ADR-RUN-0203 freezes.
- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be declared with `default-features = false`.
- With `--features server` the crate MUST provide `impl IntoResponse for Envelope<T>`.
- With `--features server` the crate MUST provide the `IntoMcp::into_mcp` conversion.
- Every server-stack item MUST be inside code gated by `#[cfg(feature = "server")]`.
- In `crates/sc-command/Cargo.toml` the crate MUST declare the optional `schema` feature as `schema = ["dep:schemars", "dep:utoipa"]`.
- In `crates/sc-command/Cargo.toml` the `server` feature MUST list `schema` and `dep:utoipa-axum` besides `dep:axum` and `dep:rmcp`.
- In `crates/sc-command/Cargo.toml` the dependency `schemars` MUST be at the identity ADR-RUN-0203 freezes.
- In `crates/sc-command/Cargo.toml` the dependency `utoipa` MUST be at the identity ADR-RUN-0203 freezes.
- With `--features schema` alone the crate's direct non-dev dependencies MUST be exactly the default dependency set plus `schemars` and `utoipa`.
- The module that declares `Envelope<T>` MUST implement `JsonSchema` for `Envelope<T>`.
- The module that declares `Envelope<T>` MUST implement `ToSchema` for `Envelope<T>`.
- The module that declares `OpError` MUST implement `JsonSchema` for `OpError`.
- The module that declares `OpError` MUST implement `ToSchema` for `OpError`.
- The module that declares `ErrorKind` MUST implement `JsonSchema` for `ErrorKind`.
- The module that declares `ErrorKind` MUST implement `ToSchema` for `ErrorKind`.
- Each schema trait implementation MUST describe exactly the JSON its type's existing serialization emits.
- Inside the owned schema, `ErrorCode` MUST be represented by its canonical serialized leaf shape.
- The crate MUST provide the `observability` module in every feature combination.
- In `crates/sc-command/Cargo.toml` the crate MUST declare the non-default feature `test-util = []`.
- Code compiled under the `test-util` feature MUST use only the Rust standard library.

**MUST NOT statements:**

- The `default` feature list MUST NOT contain `server`.
- The `default` feature list MUST NOT contain `schema`.
- The `schema` feature MUST NOT enable the `server` feature.
- The `test-util` feature MUST NOT enable the `server` feature.
- The crate MUST NOT contain an orphan impl for `ErrorCode`.
- The crate MUST NOT define an error model that duplicates `OpError`.
- The `schema` feature MUST NOT change the JSON that REQ-CMD-0001 and REQ-CMD-0002 specify.

### Rationale

A CLI built on these crates uses `sc-command` to parse and print envelopes,
and a CLI binary must link none of axum, rmcp or sqlx
([NFR-RUN-0001](../requirements.md)): linking the daemon's server stack
would multiply the CLI's build time and binary size. Gating the two
server-side conversions behind a feature that is off by default lets the
daemon and the CLI share one crate. None of the features above permits
server dependencies in a CLI's isolated normal graph.

`serde_json` is required because `details` holds arbitrary JSON.

The `schema` schemas match the existing serialization rather than deriving
over internal enum variants, because `Envelope<T>` has a custom four-field
wire representation and `OpError` has five fields. `ErrorCode` is foreign
(`sc-observability-types`), so its schema is written inside the owned schema
rather than by an orphan impl.

The `sc-observability-types` exact version pin is temporary (ADR-RUN-0017).
The `observability` module and the `test-util` doubles add no third-party
dependency.

This item is the owner of the list of third-party crates `sc-command` may
depend on. The repository-level boundary table
([REQ-RUN-0005](../requirements.md)) refers to this item for that list and
owns only the workspace-internal and forbidden edges, which are restated for
this crate in [NFR-CMD-0002](requirements.md).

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
   7 plus exactly one line beginning with each of `axum `, `rmcp `,
   `utoipa-axum `, `schemars ` and `utoipa `, and no other line.

### Implementation Notes

Provenance. Phase C frozen amendment: the RMCP series is ADR-RUN-0203's
probe-selected series, alongside REQ-CMD-0005's nominal identity amendment;
C-3 consumes that frozen matrix. The c-1 contract added the `schema` feature;
c-1 owns the owner-local `JsonSchema`/`ToSchema` implementations in the
narrow declaration modules before c-3's later migration. 2026-10-31
amendment: ADR-RUN-0017 added the `observability` contract module and the
`test-util` doubles.

---

## NFR-CMD-0002: `sc-command` dependency boundary

2026-10-31 amendment: command remains a sibling-free leaf; its sole
additional dependent is temporarily cron for the observability port with
defaults off/no features. Full-runtime/OTLP exclusions cover normal/build
transitive identities for every production feature, not just direct normal edges.

Amended 2026-12-23 in phase-l (architect ruling R6, [ADR-RUN-0034](../architecture.md)): `sc-script` is an allowed dependent of `sc-command`; the statements are restated in MUST list form with no change of obligation.

**Status:** Active  
**Version:** 1.1.0  
**Last Updated:** 2026-12-23  

### Requirement Statement

**MUST statements:**

- In every feature combination, including `server`, `sc-command` MUST depend on the published crate `sc-observability-types` at exact `=1.5.0`.

**MUST NOT statements:**

- In every feature combination, including `server`, `sc-command` MUST NOT depend on another crate of this workspace (`sc-config`, `sc-transport` or `sc-runtime`).
- In every feature combination, including `server`, `sc-command` MUST NOT depend, directly or transitively, on the crate `sc-observability` (the logging runtime) or on its OTel export crate `sc-observability-otlp`.

### Implementation Notes

The `=1.5.0` pin is temporary under the ADR-RUN-0017 bridge; it is removed
when the actual upstream capability is consumed.
`cargo tree` enforces the logging crates and the sibling crates.
`sc-observability-types` is an allowed dependency and is not a forbidden
edge. sc-lint 0.8.0 rejects a forbidden edge whose target is not a workspace
member, so `forbidden_edges` does not name `sc-observability` or
`sc-observability-otlp`. `sc-config`, `sc-transport`, `sc-runtime`, and
`sc-runtime-db-sqlite` are workspace members, so
`boundaries/sc-command/sc-command.toml` lists those edges under
`forbidden_edges` ([REQ-RUN-0005](../requirements.md)). `sc-cron` stays off
that list until it is a workspace member. Cargo.toml inspection and
`cargo tree` still enforce the sibling edges. `allowed_dependents` is
`sc-runtime` plus `sc-cron` (temporarily, under ADR-RUN-0017) plus
`sc-script` (phase-l, [ADR-RUN-0034](../architecture.md)); a dependent is not
a dependency, so command remains a leaf. Sprint a-5 deleted `crates/sc-command/lint-edge/` when `crates/sc-runtime`
landed. The third-party crates
`sc-command` may depend on are listed in [NFR-CMD-0001](requirements.md).
`sc-lint lint sc-boundary` checks inter-crate edges and the public facade
list only; it has no cargo-feature key, so the feature-conditional
dependencies on axum and rmcp are checked with `cargo tree`.

### Rationale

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
   `boundaries/sc-command/sc-command.toml`. Root `just lint` across all four
   manifests stays with sprint a-5.

## NFR-CMD-0003: `sc-command` never panics; `into_mcp` error exception

2026-10-31 explicit exception: ADR-RUN-0017 allows only the fixed
`ServiceName::new("noop")` invariant under exact inspected types 1.5.0,
never caller/environment data. `CanonicalLog::emit` returns canonical foreign
EventError. The rest of this panic/error rule remains in force; moving an
existing expect into command without this amendment would violate it.

**Status:** Active  
**Version:** 1.1.0  

### Requirement Statement

The public items covered include constructors of `Envelope<T>` and
`OpError`, `From<Result<T, OpError>> for Envelope<T>`, the serde
implementations, `IntoResponse::into_response` for `Envelope<T>`, and
`IntoMcp::into_mcp`. A serialization-error response is HTTP 500 with code
`ENVELOPE.SERIALIZATION`. A conversion failure includes a `T` whose `Serialize`
implementation returns an error.

The repository-wide rule is owned by [NFR-RUN-0009](../requirements.md) and
applies to `crates/sc-command/src` unchanged. A panic construct is
`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or
panicking `[]` indexing, reachable from a public function. There is no allowance for a
commented exception. Test code (`#[cfg(test)]` modules and
`crates/sc-command/tests/`) is exempt. This item adds only the
`sc-command`-specific points below.

**MUST statements:**

- When a conversion fails inside `into_response`, `into_response` MUST
  return a serialization-error response.
- When a conversion fails inside `into_mcp`, `into_mcp` MUST return
  `Err(McpError)`.
- `IntoMcp::into_mcp` and `Ops::build` MUST be the only public functions
  of `sc-command` that return a `Result`, apart from the serde
  implementations.

**MUST NOT statements:**

- A public function, method or trait implementation of `sc-command` MUST
  NOT panic on any caller input.
- Non-test code in `crates/sc-command/src` MUST NOT contain a panic
  construct other than the noop service-name `expect`.

### Rationale

These conversions run inside the request handlers of a long-lived daemon. A
panic there aborts the request, or the whole process under some panic
settings, and the client receives no envelope it can parse. Library errors
in this repository are typed values, not panics
([ADR-RUN-0006](../architecture.md)). The exception for `into_mcp` and
`into_response` is recorded here so that a reviewer applying the typed-enum
rule does not reject the two signatures that rmcp and axum require.

The same repository rule requires a fallible public function to return
`Result<T, E>` where `E` is a typed error enum owned by the crate
(`ConfigError`, `TransportError` and `RuntimeError` in the other three
crates). It applies to errors a crate itself originates, and it is decided
in this document for `sc-command` (the design states it for `sc-config`
only). Two `sc-command` signatures are the recorded exception, because a
third-party crate dictates them: `sc_command::IntoMcp::into_mcp` returns
`Result<CallToolResult, McpError>` with rmcp's `ErrorData` (imported as
`McpError`), which is what an rmcp `#[tool]` function must return; and
axum's `IntoResponse::into_response` is infallible. `into_mcp` and `Ops::build` are the only
fallible public functions this document requires of `sc-command`.
`Ops::build(self) -> Result<Built<S>, OpError>` reports duplicate or
prefix-conflicting operation names (code `OPS.DUPLICATE_NAME`, kind
`invalid_input`) instead of panicking; `Ops::add` cannot fail, and
`OpName::new` and `ViewUri::new` are non-panicking `const fn`s returning
`Option`, so an invalid literal bound in a `const` item is a compile error
in the caller (owner decision, 2026-12-19). v0.1 does
not add an `sc-command` error enum. No function required by
[REQ-CMD-0001](requirements.md) through [REQ-CMD-0006](requirements.md)
originates an error other than through serde or rmcp.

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
   types serde dictates, the only public functions returning a `Result` are
   `IntoMcp::into_mcp`, whose error type is rmcp's `McpError`, and
   `Ops::build`, whose error type is `OpError`.
