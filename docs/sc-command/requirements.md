# `sc-command` Requirements

**ID Range:** REQ-CMD-0001 through REQ-CMD-0028 (REQ-CMD-0020 unused); NFR-CMD-0001 through NFR-CMD-0012
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-31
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
uses it to parse the answer and to print it for `--json`. Phase-n also
specifies the Doctor check trait, its open check registry and the `doctor`
operation; that registry holds checks rather than operations.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-CMD-0001 through REQ-CMD-0028 (REQ-CMD-0020 unused) | Requirements | - |
| NFR-CMD-0001 through NFR-CMD-0012 | Non-functional requirements | - |

---

## REQ-CMD-0001: Response envelope type `Envelope<T>` and its JSON shape

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the failure case's `error` is the sc-error/1 document held as `ErrorDocument` ([REQ-CMD-0002](requirements.md)); serde, deserialisation and round trip move to [REQ-CMD-0019](requirements.md), the derived traits to [REQ-CMD-0007](requirements.md). The envelope keeps its four keys.

**Status:** Active  
**Version:** 2.1.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With default features, `sc-command` MUST export the public generic type `sc_command::Envelope<T>` from its crate root.
- Serialising an `Envelope<T>` MUST produce a JSON object whose keys are exactly `version`, `ok`, `data` and `error`.
- In the success case, the serialised `error` key MUST be present with the value `null`.
- In the failure case, the serialised `data` key MUST be present with the value `null`.

### Rationale

Agents and scripts consume these responses. One fixed shape with an explicit `ok` boolean means a caller never infers success from an HTTP status or from which keys are present. The same type in the daemon (to answer) and the CLI (to parse and re-print) makes both sides agree on the shape at compile time. Present-as-`null`, rather than omitted, is decided in this document.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test in `crates/sc-command` serialises a success envelope of a sample `T` with `serde_json::to_value` and asserts: exactly the keys `version`, `ok`, `data`, `error`; `ok` is `true`; `data` equals the serialised `T`; `error` is JSON `null`.
- [ ] A unit test serialises a failure envelope and asserts: exactly the same four keys; `ok` is `false`; `data` is JSON `null`.
- [ ] Tests compare parsed JSON values, not byte strings; key order is not significant.
- [ ] A test in a crate that depends on `sc-command` with default features names `sc_command::Envelope<T>`.

### Implementation Notes

The contract version is the JSON string `"1"`; constructors stamp it and deserialisation keeps the input's value. `Envelope<T>` is an enum `Success { version: String, data: T }` or `Failure { version: String, error: Box<ErrorDocument> }` with a custom serde implementation; accessors are `version`, `is_ok`, `data` and `error`. `Envelope::into_result` consumes the envelope and returns `Result<T, Box<ErrorDocument>>`, dropping `version`; `error` still returns `Option<&ErrorDocument>` (D72). Deserialisation rejects an object whose `ok` disagrees with its content, a missing key, an unknown key or a wrong JSON type, with the stable code `ENVELOPE.DISCRIMINANT`; a new envelope key is a new contract.

### Related Documents

**Requirements:**

- REQ-CMD-0002
- REQ-CMD-0007
- REQ-CMD-0019

---

## REQ-CMD-0019: `Envelope<T>` serde implementations and lossless round trip

Split from REQ-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the deserialisation and round-trip statements of REQ-CMD-0001 (`serde::Serialize` is in REQ-CMD-0007), with the failure value read as `ErrorDocument`.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- `Envelope<T>` MUST implement `serde::Deserialize` for any `T: DeserializeOwned`.
- Deserialising an envelope whose `ok` is `true` MUST read its `data` value, including a JSON `null`, as `T` and yield the success case.
- Deserialising an envelope whose `ok` is `false` MUST read its `error` value as an `ErrorDocument` and yield the failure case.
- For any `T: Serialize + DeserializeOwned + PartialEq`, serialising an `Envelope<T>` to JSON and deserialising it back MUST yield a value equal to the original.

### Rationale

The CLI parses the daemon's envelope with the same type the daemon answers with. Discriminating on `ok` keeps a success `data: null` (for `T = ()` or `T = Option<U>`) from reading as a failure; the round trip could not otherwise hold for those `T`. `sc_error::Error` has no `Deserialize` in sc-error 0.2.0, so the failure value is read as `ErrorDocument` ([REQ-SEH-0005](../sc-error-http/requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A round-trip test, for the success case and the failure case, serialises an `Envelope<Sample>` with `serde_json::to_string`, deserialises it with `serde_json::from_str::<Envelope<Sample>>`, and asserts equality with the original.
- [ ] The same round trip for a success `Envelope<()>` asserts the serialised `data` is `null` and the result is the success case.
- [ ] The same round trip for `Envelope<Option<Sample>>` with `Some(sample)`, with `None`, and for the failure case asserts equality each time.
- [ ] `cargo test -p sc-command` (default features) runs these tests and exits 0.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0006
- REQ-SEH-0005

---

## REQ-CMD-0002: Failed-operation wire form is the sc-error/1 document

Amended 2026-12-27 (owner, phase-m, ANC-003): the CLI, HTTP and MCP return the sc-error/1 document (sc-error 0.2.0 `Error::to_json`: keys `schema`, `code`, `class`, `severity`, `message`, `details`, `hints`, `cause`) for a failed operation, in place of the `OpError` wire form with keys `kind`, `code`, `message`, `details` and `suggested_action`. The envelope keeps its shape `{version, ok, data, error}`; only `error` changes. The HTTP status comes from the class-to-status table of `sc-error-http` (ANC-009). Architect answers (pyr 2026-12-27, reversible, reported to Rand): handlers return `sc_error::Error`, and the envelope holds the document as `ErrorDocument` of `sc-error-http`, built from the error on the server and deserialised on the client. This record was the owner of the `OpError` wire keys and is now the sc-error/1 statement under the same id.

Amended 2026-12-27 (decision D88): the class-to-status list in Implementation Notes is replaced by a pointer to REQ-CMD-0022, which owns the six-entry table including `ARGUMENT` 400.

**Status:** Active
**Version:** 3.0.1
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- On the CLI, HTTP and MCP surfaces, the `error` value of a response envelope whose `ok` is `false` MUST be an sc-error/1 document.
- The failure case of `Envelope<T>` MUST hold its error as an `ErrorDocument` ([REQ-SEH-0005](../sc-error-http/requirements.md)).

### Rationale

One error document for every failure lets a consumer read an error from any sc-runtime crate, and from any surface, with one parser (ANC-001, ANC-003). The envelope keeps its four keys, so a caller still decides success from `ok` alone ([REQ-CMD-0001](requirements.md)). The change is breaking for consumers of the `OpError` keys; the npm UI package moves in the same phase and the release carries upgrade notes (ANC-003).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test in `crates/sc-command` serialises a response envelope for a failed operation with `serde_json::to_value` and asserts its `error` value has exactly the keys `schema`, `code`, `class`, `severity`, `message`, `details`, `hints` and `cause`, and `schema` is the JSON string `"sc-error/1"`.
- [ ] The same test asserts that `error` value equals the JSON parsed from `Error::to_json` of the failure's error.
- [ ] A test compiled with `--features server` asserts the `error` value in the HTTP response body and in the MCP tool result for the same failure are equal sc-error/1 documents.
- [ ] A CLI test prints a failure with `--json` and asserts the printed envelope's `error` value is an sc-error/1 document.

### Implementation Notes

The class-to-status table is stated in [REQ-CMD-0022](requirements.md) (six entries, including `ARGUMENT` 400).

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0004
- REQ-CMD-0005
- REQ-CMD-0006
- REQ-SEH-0005

---

## REQ-CMD-0003: `From<Result<T, sc_error::Error>>` for `Envelope<T>`

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the conversion takes `Result<T, sc_error::Error>` in place of `Result<T, OpError>`; a failure becomes the `ErrorDocument` built from the error.

**Status:** Active  
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With default features, `sc-command` MUST implement `From<Result<T, sc_error::Error>>` for `Envelope<T>` with no trait bound on `T`.
- Converting `Ok(value)` MUST yield the success case holding `value` unchanged.
- Converting `Err(error)` MUST yield the failure case holding `ErrorDocument::from(&error)`.
- The envelope the conversion yields MUST carry the version `"1"`.

### Rationale

Handlers and library code return `sc_error::Error` (ANC-002). With this conversion an axum handler whose return type is `Envelope<Widget>` has a one-line body, `service::create_widget(&s, input).await.into()`, and no project writes its own success-or-failure wrapping.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test converts `Ok::<Sample, sc_error::Error>(sample)` with `.into()`, serialises it, and asserts `ok` is `true`, `data` equals the serialised `sample` and `error` is `null`.
- [ ] A unit test converts `Err::<Sample, sc_error::Error>(error)` with `.into()`, serialises it, and asserts `ok` is `false`, `data` is `null` and `error` equals the JSON parsed from `error.to_json()`.
- [ ] A unit test asserts both envelopes above have `version` `"1"`.
- [ ] A test compiles `let _: Envelope<NotSerialize> = Ok(NotSerialize).into();` where `NotSerialize` implements no serde trait.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0002
- REQ-SEH-0005

---

## REQ-CMD-0004: axum `IntoResponse` for `Envelope<T>` (`server` feature)

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): split by concern. Body and success status move to [REQ-CMD-0021](requirements.md), the failure status (now from the `sc-error-http` class-to-status table) to [REQ-CMD-0022](requirements.md), serialisation failure to [REQ-CMD-0023](requirements.md). This record keeps the implementation and its feature gate.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With the `server` feature, `sc-command` MUST implement `axum::response::IntoResponse` for `Envelope<T>` where `T: serde::Serialize`.

**MUST NOT statements:**

- Without the `server` feature, `sc-command` MUST NOT implement `IntoResponse` for `Envelope<T>`.
- Without the `server` feature, `sc-command` MUST NOT reference axum.

### Rationale

An axum 0.8 handler can then declare `Envelope<T>` as its return type. Keeping axum behind `server` lets a CLI link the crate without the server stack ([NFR-CMD-0001](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test compiled with `--features server` returns an `Envelope<Sample>` from an axum handler; it compiles.
- [ ] `cargo build -p sc-command` (default features) exits 0, and `grep -rn "axum" crates/sc-command/src` shows every occurrence inside an item or module gated by `#[cfg(feature = "server")]`.

### Related Documents

**Requirements:**

- REQ-CMD-0021
- REQ-CMD-0022
- REQ-CMD-0023
- NFR-CMD-0001

---

## REQ-CMD-0021: HTTP response body and success status of `Envelope<T>`

Split from REQ-CMD-0004 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27): its body, header and success-status statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With the `server` feature, the body of the response `into_response` returns for an `Envelope<T>` MUST equal, as a JSON value, `serde_json::to_value` of that envelope.
- With the `server` feature, the response `into_response` returns MUST carry the header `Content-Type: application/json`.
- With the `server` feature, the response `into_response` returns for a success case MUST have HTTP status 200.

### Rationale

The envelope in the body stays the source of truth for agents, so the body is exactly the serialised envelope.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test compiled with `--features server` calls `.into_response()` on a success envelope and asserts: status `200`; header `content-type` is `application/json`; the body parsed as JSON equals `serde_json::to_value` of the envelope.
- [ ] A test does the same for a failure envelope and asserts the body equals `serde_json::to_value` of the envelope and has `ok` `false`.

### Related Documents

**Requirements:**

- REQ-CMD-0004
- REQ-CMD-0022

---

## REQ-CMD-0022: HTTP status of a failure from the `sc-error-http` class-to-status table

Split from REQ-CMD-0004 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand, ANC-009): the status comes from the `sc-error-http` class-to-status table instead of `ErrorKind::http_status_code`; the statuses do not change.

Amended 2026-12-27 (decision D88): the table also maps `ARGUMENT`, sc-error's standard class, to 400, because sc-cron and sc-script errors now use `ARGUMENT` and would otherwise get 500; the five existing entries stay.

**Status:** Active
**Version:** 1.1.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With the `server` feature, the HTTP status of the response for a failure case MUST be the status that the sc-command class-to-status table gives for the `class` of its `error`.
- The sc-command class-to-status table MUST map `ARGUMENT` to 400, `INVALID_INPUT` to 400, `NOT_FOUND` to 404, `CONFLICT` to 409, `UNAVAILABLE` to 503 and `INTERNAL` to 500.

### Rationale

REST clients, proxies and monitoring that look only at the status still behave sensibly (retries on 5xx, none on 4xx). The table is the former `ErrorKind` table (`crates/sc-command/src/error.rs`), so no status changes; mapping through `sc-error-http` keeps one mapping for every sc-error user (ANC-009).

### Success Criteria

**Acceptance Criteria:**

- [ ] For each of the six classes, a test compiled with `--features server` builds a failure envelope from an `sc_error::Error` of that class, calls `.into_response()`, and asserts the status from the table.
- [ ] A test asserts the sc-command class-to-status table has exactly those six entries.
- [ ] A test compiled with `--features server` asserts that an error with code `CRON.INVALID_CRON` produces HTTP status 400.

### Implementation Notes

A class with no entry gets 500 ([REQ-SEH-0002](../sc-error-http/requirements.md)).

### Related Documents

**Requirements:**

- REQ-CMD-0004
- REQ-SEH-0002

---

## REQ-CMD-0023: `into_response` when serialising `T` fails

Split from REQ-CMD-0004 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27): its serialisation-failure statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- When serialising `T` fails, `into_response` MUST return HTTP 500 with a JSON envelope whose `error.code` is `ENVELOPE.SERIALIZATION`.

**MUST NOT statements:**

- `into_response` MUST NOT panic ([NFR-CMD-0003](requirements.md)).

### Rationale

A daemon request handler must always answer with an envelope a client can parse.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test compiled with `--features server` wraps a type whose `Serialize` always fails in a success envelope, calls `.into_response()`, completes without panicking, and asserts status 500 and `error.code` `ENVELOPE.SERIALIZATION`.

### Related Documents

**Requirements:**

- REQ-CMD-0004
- NFR-CMD-0003

---

## REQ-CMD-0005: `IntoMcp` trait shape (`server` feature)

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): split by concern. The implementation and envelope content move to [REQ-CMD-0024](requirements.md) (for `Result<T, sc_error::Error>`), error handling to [REQ-CMD-0025](requirements.md). This record keeps the trait and its feature gate.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- When the `server` feature is enabled, `sc-command` MUST export the trait `sc_command::IntoMcp` as public API.
- The trait `sc_command::IntoMcp` MUST have `into_mcp()` as its only method.

**MUST NOT statements:**

- When the `server` feature is disabled, the trait `IntoMcp` MUST NOT exist.
- When the `server` feature is disabled, the crate `sc-command` MUST NOT reference rmcp.

### Rationale

An rmcp tool body is one line, `service::create_widget(&self.stores, input).await.into_mcp()`. `into_mcp()` returns `Result<CallToolResult, McpError>` because rmcp dictates a `#[tool]` signature; this is the recorded exception of [NFR-CMD-0003](requirements.md). The trait name `IntoMcp` is decided in this document.

### Success Criteria

**Acceptance Criteria:**

- [ ] A doc test compiled with `--features server`, outside the crate, writes `use sc_command::IntoMcp;` and calls `into_mcp()`; it compiles. In the `pub trait IntoMcp` item of `crates/sc-command/src`, `into_mcp` is the only `fn`.
- [ ] `grep -rn "rmcp" crates/sc-command/src` shows every occurrence inside an item or module gated by `#[cfg(feature = "server")]`.

### Implementation Notes

`IntoMcp` is sealed by a private supertrait and requires `Sized`; `into_mcp` takes `self` by value; dispatch is static. `McpError` is `rmcp::ErrorData`, re-exported as `sc_command::McpError`. `CallToolResult` is from the rmcp version ADR-RUN-0203 freezes.

### Related Documents

**Requirements:**

- REQ-CMD-0024
- REQ-CMD-0025
- NFR-CMD-0003

---

## REQ-CMD-0024: `into_mcp` implementation and the envelope it delivers

Split from REQ-CMD-0005 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the implementation is for `Result<T, sc_error::Error>` in place of `Result<T, OpError>`.

**Status:** Active
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- When the `server` feature is enabled, `sc-command` MUST implement `sc_command::IntoMcp` for `Result<T, sc_error::Error>` where `T: serde::Serialize`.
- `into_mcp()` MUST first form the same envelope that `Envelope::<T>::from(result)` produces ([REQ-CMD-0003](requirements.md)).
- `into_mcp()` MUST place the envelope it formed, as JSON, in the content of the `CallToolResult` it returns.
- The envelope JSON delivered through MCP MUST equal, as a JSON value, the body that `into_response` ([REQ-CMD-0021](requirements.md)) produces for the same result.

### Rationale

An MCP client then sees exactly the envelope a REST client sees, as every surface must ([REQ-RUN-0203](../requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test compiled with `--features server` calls `Ok::<Sample, sc_error::Error>(sample).into_mcp()` and asserts the result is `Ok`, `is_error` is not `Some(true)`, and the envelope in `structured_content` has `ok` `true` and `data` equal to the serialised `sample`.
- [ ] A test calls `Err::<Sample, sc_error::Error>(error).into_mcp()` and asserts `is_error` is `Some(true)` and the envelope has `ok` `false`, `data` `null` and `error` equal to the parse of `error.to_json()`.
- [ ] For both inputs a test asserts the envelope in `structured_content` equals the parsed body of `Envelope::from(same_result).into_response()`; the text content item holds the same JSON as a string.

### Implementation Notes

Success uses `CallToolResult::structured` (`is_error` `Some(false)`); failure uses `CallToolResult::structured_error` (`is_error` `Some(true)`).

### Related Documents

**Requirements:**

- REQ-CMD-0005
- REQ-CMD-0003
- REQ-CMD-0021

---

## REQ-CMD-0025: `into_mcp` error handling

Split from REQ-CMD-0005 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the service error is an `sc_error::Error` in place of an `OpError`.

**Status:** Active
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST NOT statements:**

- An `sc_error::Error` from the service MUST NOT be turned into `Err(McpError)` by `into_mcp()`.
- `into_mcp()` MUST NOT panic ([NFR-CMD-0003](requirements.md)).

### Rationale

An MCP protocol error would hide the envelope from the client. `into_mcp()` returns `Err(McpError)` only when serialising the envelope fails, as `ErrorData::internal_error` carrying the code `ENVELOPE.SERIALIZATION`.

### Success Criteria

**Acceptance Criteria:**

- [ ] The failure test of [REQ-CMD-0024](requirements.md) asserts the result of `Err(error).into_mcp()` is `Ok`.
- [ ] A test calls `.into_mcp()` on `Ok(value)` of a type whose `Serialize` always fails and completes without panicking.

### Related Documents

**Requirements:**

- REQ-CMD-0005
- REQ-CMD-0024
- NFR-CMD-0003

---

## REQ-CMD-0006: `Envelope` JSON round-trip is lossless for CLI `--json`

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the `error.details` statement moves to [REQ-CMD-0010](requirements.md); the failure value is the sc-error/1 document read as `ErrorDocument`.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- For `T = serde_json::Value`, deserialising a response envelope into `Envelope<T>` and serialising it again MUST yield a JSON value equal to the input.
- That round trip MUST keep, in the output, each key whose input value is `null`, with the value `null`.
- That round trip MUST output the `version` value read from the input.

### Rationale

A CLI's `--json` flag prints the envelope it received from the daemon unchanged. If the round trip lost or rewrote anything, the CLI's output would differ from the API's, notably when a newer daemon sends payload fields the CLI does not know. A typed `T` that ignores unknown fields is outside this requirement; a CLI that must print unchanged uses `Envelope<serde_json::Value>`. Equality is `serde_json::Value` equality.

### Success Criteria

**Acceptance Criteria:**

- [ ] A fixture in `crates/sc-command/tests/` holds a success envelope whose `data` has a nested object and an array; a test deserialises it into `Envelope<serde_json::Value>`, serialises it, and asserts equality with the parsed fixture.
- [ ] A failure fixture whose `error` is an sc-error/1 document passes the same test.
- [ ] A test asserts the success output has `error` `null` and the failure output has `data` `null`.
- [ ] A test feeds an envelope whose `version` differs from `"1"` and asserts the output `version` equals the input.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0010
- REQ-SEH-0005

---

## REQ-CMD-0007: Trait implementations of `Envelope<T>`

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the failure type is `sc_error::Error` as sc-error ships it, and `ErrorDocument` carries `Clone` and `PartialEq` ([REQ-SEH-0005](../sc-error-http/requirements.md)); the `OpError` and `ErrorKind` trait sets are retired. The `Envelope<T>` trait statements, including `serde::Serialize`, move here from REQ-CMD-0001.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- `Envelope<T>` MUST implement `serde::Serialize` for any `T: Serialize`.
- `Envelope<T>` MUST implement `Debug` where `T: Debug`.
- `Envelope<T>` MUST implement `Clone` where `T: Clone`.
- `Envelope<T>` MUST implement `PartialEq` where `T: PartialEq`.

### Rationale

The CLI compares and copies parsed envelopes, and the round-trip tests need `PartialEq` and `Debug`. These derive through the failure value because `ErrorDocument` implements them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile-time check requires `Envelope<Sample>: serde::Serialize + Debug + Clone + PartialEq` for a `Sample` deriving those traits.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-SEH-0005

---

## REQ-CMD-0008: No error-code or error type of `sc-command`'s own

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): `code` is sc-error's code text and `sc_observability_types::ErrorCode` leaves the error path; the statement that `code` has that type is withdrawn. The no-duplicate-error-model statement moves here from NFR-CMD-0001.

**Status:** Active
**Version:** 2.1.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST NOT statements:**

- `Envelope<T>` and its conversions MUST NOT use `sc_observability_types::ErrorCode`.
- `sc-command` MUST NOT define a hand-written error-code type.
- `sc-command` MUST NOT define a type that duplicates `ErrorDocument`.
- `sc-command` MUST NOT define a type that duplicates `sc_error::Error`.

### Rationale

An error code is declared once with `sc_error::error_codes!` and crosses crates as `sc_error::Error` (ANC-002); a second code type or error type in `sc-command` would need conversion code again. Amended 2026-12-27 (decision D11, ADR-CMD-0002): the error-code enum generated by sc-command's one `sc_error::error_codes!` invocation is not hand-written and is allowed.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rn "ErrorCode" crates/sc-command/src` finds no use in the envelope, its serde or its conversions.
- [ ] Inspection of `crates/sc-command/src`: no hand-written type defined there is an error-code type, the only error-code enum is the one generated by sc-command's single `sc_error::error_codes!` invocation, and no type duplicates `ErrorDocument` or `sc_error::Error`.

### Related Documents

**Requirements:**

- REQ-CMD-0002
- ADR-CMD-0004

---

## REQ-CMD-0009: Remediation steps become sc-error/1 `hints`

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): `suggested_action` is gone; remediation steps become the document's `hints`, in order. Amended again 2026-12-27 (architect answer 3 follow-through, pyr): `sc_observability_types` leaves the error path; remediation steps are plain hint strings declared on the sc-error code with `error_codes!`, carried into `ErrorDocument.hints` in order, so the `Remediation`/`RecoverableSteps` input statement is replaced. Amended 2026-12-27 (phase-m, architect decision D77): `error_codes!` accepts exactly one literal hint per row, so hints added with `with_hint` come first in call order and the row's hint comes last.

**Status:** Active
**Version:** 2.2.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- The `hints` of a failure's sc-error/1 document MUST list each hint added with `with_hint`, in call order, followed by the hint declared on its code's `error_codes!` row.

**MUST NOT statements:**

- `sc-command` MUST NOT take an `sc_observability_types::Remediation` value as input for a failure.
- `sc-command` MUST NOT take an `sc_observability_types::RecoverableSteps` value as input for a failure.
- `sc-command` MUST NOT define a remediation type of its own.

### Rationale

`hints` is the sc-error/1 place for recovery advice an agent can act on without a human. Declaring the standing hint on the code's `error_codes!` row keeps a failure's default advice next to its code, `with_hint` adds advice known only at the call site, and keeps `sc-observability-types` off the error path (ADR-CMD-0004).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test declares a code with the hint `retry` in `error_codes!`, builds a failure of it with `.with_hint("run my-app daemon start")`, serialises the envelope, and asserts `error.hints` is `["run my-app daemon start", "retry"]`.
- [ ] `grep -rnE "Remediation|RecoverableSteps" crates/sc-command/src` finds no use on the failure path, and no type defined there is a remediation type.

### Related Documents

**Requirements:**

- REQ-CMD-0002

---

## REQ-CMD-0010: `error.details` survives the envelope round trip unchanged

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): `details` is the sc-error/1 document's `details`, held by `ErrorDocument` as arbitrary JSON ([REQ-SEH-0005](../sc-error-http/requirements.md)); the `error.details` statement moves here from REQ-CMD-0006.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- For any `T`, deserialising a response envelope into `Envelope<T>` and serialising it again MUST yield an `error.details` value equal to the input's.

### Rationale

The CLI's `--json` output must reproduce the daemon's error exactly ([REQ-CMD-0006](requirements.md)), including context fields the CLI has no struct for.

### Success Criteria

**Acceptance Criteria:**

- [ ] A failure fixture whose `error.details` holds nested JSON is deserialised into `Envelope<Sample>` and serialised again; a test asserts `error.details` equals the fixture's.

### Related Documents

**Requirements:**

- REQ-CMD-0006
- REQ-SEH-0005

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

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): a handler returns a future of `Result<Resp, sc_error::Error>` in place of `Result<Resp, OpError>`.

**Status:** Active
**Version:** 3.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

Definitions: A surface is one of HTTP and MCP. An operation name is the dotted `&'static str` constant of `api-types` (for example `widget.create`) that names one operation on every surface.

**MUST statements:**

- With `--features server`, `Ops::add::<Req, Resp, _, _>(name, surfaces, handler)` MUST fail to compile when `handler` does not take `Req` and return a future of `Result<Resp, sc_error::Error>`.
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

## REQ-CMD-0013: `Envelope` and `ScError` schemas as OpenAPI components

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the component `ScError` replaces `OpError` and `ErrorKind`.

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With `--features schema`, an OpenAPI document that declares `Envelope<T>` as a response body MUST contain `ScError` as an entry of `components.schemas`.
- With `--features schema`, the failure branch of the envelope schema MUST reference `ScError`.
- With `--features schema`, the example `envelope_openapi` MUST print an OpenAPI document whose `components.schemas` holds `Envelope` and `ScError`.
- Two runs of the example `envelope_openapi` MUST print the same bytes.

### Rationale

A client generated from the spec must see the envelope and the one declared error shape (issue #435, ANC-003). The example is the single source of the TypeScript `Envelope` and error types of the `sc-runtime-ui` package (ANC-018, ANC-019).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test under `--features schema` builds an `OpenApi` document whose one path returns `Envelope<Body>` and asserts `components.schemas` holds `ScError` and the failure branch's `error` is a `$ref` to `ScError`.
- [ ] A test under `--features schema` validates a real success and a real failure `Envelope<Body>` against the declared `Envelope_Body` schema.
- [ ] `crates/sc-command/tests/envelope_openapi.rs` asserts the example's output equals the committed `packages/sc-runtime-ui/schema/envelope.openapi.json`; the test never writes that file.
- [ ] Two runs of `cargo run -p sc-command --example envelope_openapi --features schema` print identical bytes.

### Implementation Notes

The example is `crates/sc-command/examples/envelope_openapi.rs` with `required-features = ["schema"]`.

### Related Documents

**Requirements:**

- REQ-CMD-0001
- REQ-CMD-0002
- NFR-CMD-0001

---

## NFR-CMD-0001: `sc-command` links axum and rmcp only behind `server`

2026-12-19 amendment (phase-j, A7, REQ-CMD-0012): the `server` feature also enables `schema` and the optional crate `utoipa-axum`, because `Ops::add` builds the utoipa path. It stays out of the default graph.

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): split by concern into NFR-CMD-0004 to NFR-CMD-0011; the default dependency set gains `sc-error` and `sc-error-http`; the `OpError`, `ErrorKind` and `ErrorCode` statements are withdrawn (those types leave the failure path; the schema component is `ScError`, REQ-CMD-0013, and the no-duplicate-error statement is REQ-CMD-0008).

**Status:** Active  
**Version:** 2.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be declared `optional = true`.
- In `crates/sc-command/Cargo.toml` the dependency `rmcp` MUST be declared `optional = true`.
- The optional dependency `axum` MUST be enabled only by the `server` feature.
- The optional dependency `rmcp` MUST be enabled only by the `server` feature.

### Rationale

A CLI built on these crates uses `sc-command` to parse and print envelopes, and a CLI binary must link none of axum, rmcp or sqlx ([NFR-RUN-0001](../requirements.md)): linking the daemon's server stack would multiply the CLI's build time and binary size. Gating the two server-side conversions behind a feature that is off by default lets the daemon and the CLI share one crate. This item and NFR-CMD-0004 to NFR-CMD-0011 own the list of third-party crates `sc-command` may depend on ([REQ-RUN-0005](../requirements.md) refers here).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-command -e normal --prefix none` (default features) prints no line beginning with `axum ` or `rmcp `.
- [ ] `cargo tree -p sc-command -e normal --prefix none --features server` prints a line beginning with `axum ` and a line beginning with `rmcp `.
- [ ] Inspection of `crates/sc-command/Cargo.toml`: `axum` and `rmcp` each have `optional = true`, and only the `server` entry of `[features]` enables them.
- [ ] CI runs `cargo test -p sc-command` and `cargo test -p sc-command --features server` through the `just test` recipe ([REQ-RUN-0004](../requirements.md)).

### Implementation Notes

Provenance. Phase C frozen amendment: the RMCP series is ADR-RUN-0203's probe-selected series. The c-1 contract added the `schema` feature. 2026-10-31 amendment: ADR-RUN-0017 added the `observability` contract module and the `test-util` doubles.

### Related Documents

**Requirements:**

- NFR-CMD-0004
- NFR-CMD-0005
- NFR-CMD-0006
- NFR-CMD-0007
- NFR-CMD-0008
- NFR-CMD-0009
- NFR-CMD-0010
- NFR-CMD-0011

---

## NFR-CMD-0004: `sc-command` with default features

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the default-feature statements; the `OpError` and `ErrorKind` statements are withdrawn and the conversion takes `sc_error::Error`.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With default features, `sc-command` MUST compile.
- With default features, `sc-command` MUST provide the type `Envelope<T>`.
- With default features, `sc-command` MUST provide `From<Result<T, sc_error::Error>>` for `Envelope<T>`.

### Rationale

A CLI parses and prints envelopes with default features only, so everything it needs is outside `server`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo test -p sc-command` (default features) exits 0 and its tests name `Envelope<T>` and convert a `Result<T, sc_error::Error>`.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- REQ-CMD-0003

---

## NFR-CMD-0005: `sc-command` direct dependency sets per feature

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the dependency-set statements; the default dependency set gains `sc-error` and `sc-error-http`, because `Envelope<T>` holds an `ErrorDocument` and its conversion takes `sc_error::Error`.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With default features, the direct non-dev dependencies of `sc-command` MUST be exactly the default dependency set.
- With `--features server`, the direct non-dev dependencies of `sc-command` MUST be exactly the default dependency set plus `axum`, `rmcp`, `utoipa-axum`, `schemars` and `utoipa`.
- With `--features schema` alone, the direct non-dev dependencies of `sc-command` MUST be exactly the default dependency set plus `schemars` and `utoipa`.
- In `crates/sc-command/Cargo.toml` the dependency `sc-observability-types` MUST be pinned at exact version `=1.5.0` (ADR-RUN-0017).

### Rationale

None of the features permits server dependencies in a CLI's normal graph. `serde_json` is required because `details` holds arbitrary JSON. The `sc-observability-types` pin is temporary (ADR-RUN-0017).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-command -e normal --depth 1 --prefix none` (default features) prints, below the root line, exactly one line beginning with each of `serde `, `serde_json `, `sc-observability-types `, `sc-error ` and `sc-error-http `, and no other; the `sc-observability-types ` line is version 1.5.0.
- [ ] The same command with `--features server` prints those lines plus exactly one line beginning with each of `axum `, `rmcp `, `utoipa-axum `, `schemars ` and `utoipa `, and no other.
- [ ] The same command with `--features schema` prints the default lines plus `schemars ` and `utoipa `, and no other.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- NFR-CMD-0002

---

## NFR-CMD-0006: `sc-command` axum and rmcp versions

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the axum and rmcp version statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be at version 0.8.9.
- In `crates/sc-command/Cargo.toml` the dependency `axum` MUST be declared with `default-features = false`.
- In `crates/sc-command/Cargo.toml` the dependency `rmcp` MUST be at the version ADR-RUN-0203 freezes.

### Rationale

The server stack is frozen once for the workspace (ADR-RUN-0203); disabling axum's default features keeps unused transports out of the daemon.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-command/Cargo.toml` and `Cargo.lock`: axum resolves to 0.8.9 with `default-features = false`; rmcp resolves to the version ADR-RUN-0203 records.

### Related Documents

**Requirements:**

- NFR-CMD-0001

---

## NFR-CMD-0007: `sc-command` `schema` feature declaration

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the `schema` feature statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the crate MUST declare the optional `schema` feature as `schema = ["dep:schemars", "dep:utoipa"]`.
- In `crates/sc-command/Cargo.toml` the `server` feature MUST list `schema` and `dep:utoipa-axum` besides `dep:axum` and `dep:rmcp`.

**MUST NOT statements:**

- The `default` feature list MUST NOT contain `schema`.
- The `schema` feature MUST NOT enable the `server` feature.

### Rationale

`Ops::add` builds the utoipa path, so `server` needs `schema` (REQ-CMD-0012); `schema` alone lets a client crate emit the OpenAPI document without the server stack.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-command/Cargo.toml` `[features]`: `schema` and `server` are as stated, `default` lists neither `schema` nor `server`, and `schema` does not list `server`.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- REQ-CMD-0012

---

## NFR-CMD-0008: `sc-command` `server` feature gating

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the `server` gating statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- With `--features server`, `sc-command` MUST provide `impl IntoResponse for Envelope<T>`.
- With `--features server`, `sc-command` MUST provide the `IntoMcp::into_mcp` conversion.
- Every server-stack item MUST be inside code gated by `#[cfg(feature = "server")]`.

**MUST NOT statements:**

- The `default` feature list MUST NOT contain `server`.

### Rationale

The server conversions exist only where the daemon enables them, so a CLI's normal graph links no server crate ([NFR-RUN-0001](../requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo test -p sc-command --features server` exits 0 and exercises both conversions.
- [ ] `grep -rnE "axum|rmcp" crates/sc-command/src` shows every match inside an item or module gated by `#[cfg(feature = "server")]`.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- REQ-CMD-0004
- REQ-CMD-0005

---

## NFR-CMD-0009: `sc-command` schemars and utoipa identities

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the schemars and utoipa identity statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- In `crates/sc-command/Cargo.toml` the dependency `schemars` MUST be at the identity ADR-RUN-0203 freezes.
- In `crates/sc-command/Cargo.toml` the dependency `utoipa` MUST be at the identity ADR-RUN-0203 freezes.

### Rationale

The schema crates are frozen with the server stack so the generated OpenAPI document is reproducible.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `Cargo.lock`: `schemars` and `utoipa` resolve to the name and version ADR-RUN-0203 records.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- NFR-CMD-0007

---

## NFR-CMD-0010: `Envelope<T>` schema implementations

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the schema-implementation statements for `Envelope<T>`; the `OpError`, `ErrorKind` and `ErrorCode` schema statements are withdrawn, and the error schema is the `ScError` component (REQ-CMD-0013).

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- The module that declares `Envelope<T>` MUST implement `JsonSchema` for `Envelope<T>`.
- The module that declares `Envelope<T>` MUST implement `ToSchema` for `Envelope<T>`.
- Each schema trait implementation MUST describe exactly the JSON its type's serialization emits.

**MUST NOT statements:**

- The `schema` feature MUST NOT change the JSON that REQ-CMD-0001 and REQ-CMD-0002 specify.

### Rationale

`Envelope<T>` has a custom four-key wire form, so its schema is written to match that serialization rather than derived over internal enum variants.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test under `--features schema` validates a real success and a real failure envelope against the schema `Envelope<T>` declares (REQ-CMD-0013).
- [ ] A test serialises the same envelope with and without `--features schema` and asserts equal JSON.

### Related Documents

**Requirements:**

- NFR-CMD-0001
- REQ-CMD-0013

---

## NFR-CMD-0011: `sc-command` `observability` module and `test-util` feature

Split from NFR-CMD-0001 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the `observability` and `test-util` statements, unchanged.

**Status:** Active  
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- `sc-command` MUST provide the `observability` module in every feature combination.
- In `crates/sc-command/Cargo.toml` the crate MUST declare the non-default feature `test-util = []`.
- Code compiled under the `test-util` feature MUST use only the Rust standard library.

**MUST NOT statements:**

- The `test-util` feature MUST NOT enable the `server` feature.

### Rationale

ADR-RUN-0017 added the `observability` contract module and the `test-util` doubles; they add no third-party dependency.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo build -p sc-command` with default features, with `--features server` and with `--features test-util` each exit 0 and expose `sc_command::observability`.
- [ ] Inspection of `crates/sc-command/Cargo.toml`: `test-util = []`; code under `#[cfg(feature = "test-util")]` names no crate other than `std`, `core` and `alloc`.

### Related Documents

**Requirements:**

- NFR-CMD-0001

---

## NFR-CMD-0002: `sc-command` dependency boundary

2026-10-31 amendment: command remains a sibling-free leaf; its sole
additional dependent is temporarily cron for the observability port with
defaults off/no features. Full-runtime/OTLP exclusions cover normal/build
transitive identities for every production feature, not just direct normal edges.

Amended 2026-12-23 in phase-l (architect ruling R6, [ADR-RUN-0034](../architecture.md)): `sc-script` is an allowed dependent of `sc-command`; the statements are restated in MUST list form with no change of obligation.

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): `Envelope<T>` holds an `ErrorDocument` of `sc-error-http`, so `sc-error-http` is the one workspace crate `sc-command` may depend on.

Amended 2026-12-27 (phase-m, architect decision D7): `sc-error-http` is an extension module outside this workspace (REQ-SEH-0006), so the workspace exception is removed; `sc-command` depends on no crate of this workspace.

Amended 2026-12-31 (phase-n D14, ADR-AI-0001): `sc-ai` is an allowed dependent of `sc-command`. The database adapters gain no `sc-command` edge (D14.1).

**Status:** Active  
**Version:** 2.2.0
**Last Updated:** 2026-12-31

### Requirement Statement

**MUST statements:**

- In every feature combination, including `server`, `sc-command` MUST depend on the published crate `sc-observability-types` at exact `=1.5.0`.

**MUST NOT statements:**

- In every feature combination, including `server`, `sc-command` MUST NOT depend on any crate of this workspace.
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
`sc-script` (phase-l, [ADR-RUN-0034](../architecture.md)) plus `sc-ai` (phase-n D14); a dependent is not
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
observability dependency is the types-only crate, for the `observability`
module ([ADR-RUN-0004](../architecture.md)); since phase-m its error code and
remediation types are off the error path (ADR-CMD-0004).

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

Amended 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): the failure type is `sc_error::Error` in place of the former typed error; the fallible-function statement moves to [NFR-CMD-0012](requirements.md).

Amended 2026-12-27 (phase-m, decisions D10 and D11): stale rationale on crate-owned typed error enums replaced.

**Status:** Active  
**Version:** 2.0.1
**Last Updated:** 2026-12-27

### Requirement Statement

The public items covered include constructors of `Envelope<T>`,
`From<Result<T, sc_error::Error>> for Envelope<T>`, the serde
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

Since phase-m a fallible public function of `sc-command` returns `sc_error::Error`, built from codes the crate
declares with `sc_error::error_codes!` (ADR-RUN-0006, ANC-002, decision D11). Two `sc-command` signatures differ, because a
third-party crate dictates them: `sc_command::IntoMcp::into_mcp` returns
`Result<CallToolResult, McpError>` with rmcp's `ErrorData` (imported as
`McpError`), which is what an rmcp `#[tool]` function must return; and
axum's `IntoResponse::into_response` is infallible. The list of fallible public functions is
[NFR-CMD-0012](requirements.md). `OpName::new` and `ViewUri::new` are non-panicking `const fn`s returning
`Option`, so an invalid literal bound in a `const` item is a compile error
in the caller (owner decision, 2026-12-19). No function required by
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

---

## NFR-CMD-0012: `sc-command` fallible public functions

Split from NFR-CMD-0003 on 2026-12-27 (owner, phase-m, ANC-003; architect answers pyr 2026-12-27, reversible, reported to Rand): its fallible-function statement; `Ops::build` now returns `Result<Built<S>, sc_error::Error>`.

Amended 2026-12-27 (phase-m, architect decision D10): `Envelope::into_result` is added to the allowed list.

**Status:** Active
**Version:** 1.2.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- `IntoMcp::into_mcp`, `Ops::build` and `Envelope::into_result` MUST be the only public functions of `sc-command` that return a `Result`, apart from the serde implementations.

### Rationale

Library errors are typed values (ADR-RUN-0006). `into_mcp` returns rmcp's `McpError` because rmcp dictates a `#[tool]` signature; `into_response` is infallible because axum dictates it; `Ops::build` reports duplicate or prefix-conflicting operation names (code `OPS.DUPLICATE_NAME`, class `INVALID_INPUT`) as an `sc_error::Error` instead of panicking. `Ops::add` cannot fail, and `OpName::new` and `ViewUri::new` are non-panicking `const fn`s returning `Option`. `Envelope::into_result` returns `Result<T, Box<ErrorDocument>>` because a client cannot rebuild an `sc_error::Error` from a document: sc-error 0.2.0 has no `Deserialize` (D10); the document is boxed so clippy `large_enum_variant` and `result_large_err` pass (D72).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of the public API of `crates/sc-command/src`: apart from the `serde::Serialize` and `serde::Deserialize` implementations, the only public functions returning a `Result` are `IntoMcp::into_mcp`, whose error type is `McpError`, `Ops::build`, whose error type is `sc_error::Error`, and `Envelope::into_result`, whose error type is `ErrorDocument`.

### Related Documents

**Requirements:**

- NFR-CMD-0003
- REQ-CMD-0001
- REQ-CMD-0015

---
