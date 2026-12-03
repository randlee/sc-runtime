# `sc-command` Requirements

**ID Range:** REQ-CMD-0001 through REQ-CMD-0007; NFR-CMD-0001 through NFR-CMD-0003  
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
| REQ-CMD-0001 through REQ-CMD-0007 | Requirements | - |
| NFR-CMD-0001 through NFR-CMD-0003 | Non-functional requirements | - |

---

## REQ-CMD-0001: Response envelope type `Envelope<T>` and its JSON shape

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `sc-command` is the crate in the directory `crates/sc-command`. `Envelope<T>` is the type `sc_command::Envelope<T>`, the sc-ai-cli response envelope, which is the one JSON shape every REST response, MCP tool result and CLI `--json` output uses. `T` is the type parameter of `Envelope<T>`. `U` is the type parameter of `Option<U>` when `T = Option<U>`. `OpError` is the typed error with the fields `kind`, `code`, `message`, `details` and `suggested_action` ([REQ-CMD-0002](requirements.md)). Default features are the cargo features of `sc-command` that a build enables when it passes no `--features` flag. The success case is an `Envelope<T>` that holds a `data` value of type `T`. The failure case is an `Envelope<T>` that holds an `error` value of type `OpError`. The serialised object is the JSON object that an `Envelope<T>` serialises to. Deserialisation is the reading of a JSON value into an `Envelope<T>` through `serde::Deserialize`. The input is the JSON value that deserialisation reads. The envelope contract version, also called the contract version, is the version of the envelope contract, which the key `version` carries. The round trip is serialising an `Envelope<T>` to JSON and deserialising the JSON back. The original is the `Envelope<T>` that the round trip starts from. A key set is the set of keys of the JSON object of an envelope. An unknown key is a key of the input object other than `version`, `ok`, `data` and `error`. Lossless means that deserialising a JSON envelope into `Envelope<T>` and serialising the result again produces a JSON value equal to the input ([REQ-CMD-0006](requirements.md)).

The choice that a key is present as `null`, as opposed to omitted, is decided in this document; the design gives only the key list.

Key order in the serialised object is not significant.

A `data` of `null` never by itself means "failure": for `T = ()` and for `T = Option<U>` a success envelope legitimately carries `data: null`. Discrimination on `ok` is decided in this document; it follows from the round-trip obligation, which could not otherwise hold for those `T`.

The traits `Debug`, `Clone` and `PartialEq` are decided in this document; the round-trip tests need `PartialEq` and `Debug`. The same traits are required of `OpError` by [REQ-CMD-0002](requirements.md).

A derived `Deserialize` on a struct of `Option` fields is not the representation because it would read a success `data: null` as "no data".

A new envelope key is a new contract.

Unknown fields inside `data` stay lossless ([REQ-CMD-0006](requirements.md)).

**MUST statements:**

- The crate `sc-command` MUST export the public generic type `sc_command::Envelope<T>` from the crate root of `sc-command`.
- The type `sc_command::Envelope<T>` MUST be available with default features.
- `Envelope<T>` MUST implement `serde::Serialize` for any `T: Serialize`.
- `Envelope<T>` MUST implement `serde::Deserialize` for any `T: DeserializeOwned`.
- `Envelope<T>` MUST serialise to a JSON object with exactly the four keys `version`, `ok`, `data` and `error` and no others.
- In the success case the value of `version` in the serialised object MUST be the envelope contract version.
- In the success case the value of `ok` in the serialised object MUST be `true`.
- In the success case the value of `data` in the serialised object MUST be the serialised `T`.
- In the success case the key `error` MUST be present in the serialised object with the value `null`.
- In the failure case the value of `version` in the serialised object MUST be the envelope contract version.
- In the failure case the value of `ok` in the serialised object MUST be `false`.
- In the failure case the key `data` MUST be present in the serialised object with the value `null`.
- In the failure case the value of `error` in the serialised object MUST be the serialised `OpError`.
- Tests MUST compare parsed JSON values.
- Deserialisation MUST discriminate on the value of `ok`.
- With `ok: true`, deserialisation MUST deserialise the `data` value, including a JSON `null`, as `T`.
- With `ok: true`, the result of deserialisation MUST be the success case.
- With `ok: false`, deserialisation MUST deserialise the `error` value as `OpError`.
- With `ok: false`, the result of deserialisation MUST be the failure case.
- For any `T: Serialize + DeserializeOwned + PartialEq`, the round trip of an `Envelope<T>` in the success case MUST yield a value equal to the original.
- For any `T: Serialize + DeserializeOwned + PartialEq`, the round trip of an `Envelope<T>` in the failure case MUST yield a value equal to the original.
- The round trip of an `Envelope<T>` with `T = ()` MUST yield a value equal to the original.
- The round trip of an `Envelope<T>` with `T = Option<U>` that holds `Some` MUST yield a value equal to the original.
- The round trip of an `Envelope<T>` with `T = Option<U>` that holds `None` MUST yield a value equal to the original.
- `Envelope<T>` MUST implement `Debug` where `T: Debug`.
- `Envelope<T>` MUST implement `Clone` where `T: Clone`.
- `Envelope<T>` MUST implement `PartialEq` where `T: PartialEq`.
- The envelope contract version MUST be the JSON string `"1"`.
- Each constructor of `Envelope<T>` MUST stamp the envelope contract version as the value of `version`.
- Deserialisation MUST keep the `version` string from the input, including a value other than `"1"`.
- `Envelope<T>` MUST be an enum whose variants are `Success` and `Failure`.
- The variant `Success` of `Envelope<T>` MUST have the shape `Success { version: String, data: T }`.
- The variant `Failure` of `Envelope<T>` MUST have the shape `Failure { version: String, error: OpError }`.
- `Envelope<T>` MUST have a custom serde implementation.
- `Envelope<T>` MUST have the accessor `version`.
- `Envelope<T>` MUST have the accessor `is_ok`.
- `Envelope<T>` MUST have the accessor `data`.
- `Envelope<T>` MUST have the accessor `error`.
- Deserialisation MUST reject an object that has `ok: true` with a non-null `error`.
- Deserialisation MUST reject an object that has `ok: false` with a non-null `data`.
- Deserialisation MUST reject an object that has `ok: false` with a null `error`.
- Deserialisation MUST reject an object with a missing key.
- Deserialisation MUST reject an object with an unknown key, also when the `version` value of the object is other than `"1"`.
- Deserialisation MUST reject a value of the wrong JSON type.
- When deserialisation rejects an input for an `ok` that disagrees with the content of the object, a missing key, an unknown key or a value of the wrong JSON type, the serde error MUST include the stable code `ENVELOPE.DISCRIMINANT`.
- `Envelope::into_result` MUST consume the envelope.
- `Envelope::into_result` MUST return `Result<T, OpError>`.
- `Envelope::into_result` MUST drop `version`.

**MUST NOT statements:**

- Tests MUST NOT compare byte strings.
- The representation of `Envelope<T>` MUST NOT be a derived `Deserialize` on a struct of `Option` fields.
- The `version` string MUST NOT select a different key set.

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

Definitions: `OpError` is the public type `sc_command::OpError`, the error half of the response envelope `Envelope<T>` ([REQ-CMD-0001](requirements.md)) and the error type service functions return in `Result<T, OpError>`. `Envelope<T>` is the response envelope with the JSON keys `version`, `ok`, `data` and `error` ([REQ-CMD-0001](requirements.md)). Default features are the cargo features of `sc-command` that a build enables when it passes no `--features` flag. The wire is the JSON that `OpError` serialises to and deserialises from. A serialised `OpError` is the JSON object that serialising an `OpError` gives. The five wire keys are the JSON keys `kind`, `code`, `message`, `details` and `suggested_action` of a serialised `OpError`. A Rust field of `OpError` is empty when its value is absent. `ErrorKind` is the enum `sc_command::ErrorKind`, the type of the coarse error category `kind`. A wire spelling is the JSON string that one `ErrorKind` variant serialises to. `ErrorKind::http_status_code` is the function of `ErrorKind` that gives the HTTP status of a variant. `ErrorCode` is the type `sc_observability_types::ErrorCode` of the published crate `sc-observability-types`, a newtype over a string. An error-code type is a type that holds the stable machine-readable code that automation branches on. `Remediation` is the type `sc_observability_types::Remediation`, whose variant `Remediation::Recoverable` holds a list of recovery steps and whose variant `Remediation::NotRecoverable` holds a justification. `Diagnostic` is the type `sc_observability_types::Diagnostic`. The Rust field `remediation` is the field in which an `OpError` holds its remediation. ADR-RUN-0017 is the architecture decision record that temporarily replaces the caret requirement on `sc-observability-types` with the exact version requirement `=1.5.0`. `#[non_exhaustive]` is the Rust attribute that lets a later version add variants to an enum. `anyhow::Error` is the error type of the crate `anyhow`. `Box<dyn Error>` is a boxed `std::error::Error` trait object.

`OpError` is the error half of the response envelope `Envelope<T>`
([REQ-CMD-0001](requirements.md)) and the error type service functions return
in `Result<T, OpError>`. A generated project's `service` crate therefore uses
`sc-command` with default features; the generated workspace's crate graph,
including how `service` and `daemon` obtain `sc-command`, is owned by
[REQ-RUN-0301](../requirements.md).

This item is the owner of which `OpError` keys are present on the wire; other
items refer to "the keys defined by REQ-CMD-0002".

| Field | Meaning |
|---|---|
| `kind` | coarse error category; the HTTP status is derived from it |
| `code` | stable machine-readable code that automation branches on, for example `DAEMON.NOT_RUNNING` |
| `message` | human-readable summary |
| `details` | structured machine-readable context |
| `suggested_action` | wire name for remediation |

The type name `ErrorKind` is decided in this document. `OpError` and
`ErrorKind` implement `serde::Serialize` and `serde::Deserialize` because the
CLI parses errors it receives from the daemon. The comparison traits are
decided in this document; the round-trip tests need them, and
`sc_observability_types::ErrorCode` already implements them. `Display` and
`std::error::Error` let a consumer use `?` without a local wrapper.

The exact requirement `=1.5.0` on `sc-observability-types` is temporary under
ADR-RUN-0017. The original tested minimum was caret 1.5.0.
`sc-observability-types` 1.5.0 has no `ErrorKind`, `OpError`, or
`suggested_action`.

`ErrorCode` is a newtype over a string and serialises as a JSON string, so
`code` appears on the wire as, for example, `"DAEMON.NOT_RUNNING"`.

`ErrorKind` variants and their wire spellings are `invalid_input`,
`not_found`, `conflict`, `unavailable`, and `internal`.

[REQ-CMD-0006](requirements.md) depends on `details` returning arbitrary JSON
unchanged.

The obligations on remediation, on how `suggested_action` is serialised and
deserialised, and on `OpError::from_transport_strings` are in
[REQ-CMD-0007](requirements.md). They were moved there unchanged on 2026-12-03.

**MUST statements:**

- The crate `sc-command` MUST export the public type `sc_command::OpError` from the crate root of `sc-command`.
- The type `sc_command::OpError` MUST be available with default features.
- Every serialised `OpError` MUST contain the key `kind`.
- Every serialised `OpError` MUST contain the key `code`.
- Every serialised `OpError` MUST contain the key `message`.
- Every serialised `OpError` MUST contain the key `details`.
- Every serialised `OpError` MUST contain the key `suggested_action`.
- The key `details` of a serialised `OpError` MUST be JSON `null` when the Rust field `details` is empty.
- The key `suggested_action` of a serialised `OpError` MUST be JSON `null` when the Rust field `remediation` is empty.
- The crate `sc-command` MUST export the public enum `sc_command::ErrorKind` from the crate root of `sc-command`.
- The field `kind` of `OpError` MUST have the type `sc_command::ErrorKind`.
- The field `code` of `OpError` MUST have the type `sc_observability_types::ErrorCode` from the published crate `sc-observability-types`.
- The field `message` of `OpError` MUST have the type `String`.
- The field `details` of `OpError` MUST have the type `Option<serde_json::Value>`.
- The Rust field `remediation` of `OpError` MUST have the type `Option<sc_observability_types::Remediation>`.
- `OpError` MUST implement `serde::Serialize`.
- `OpError` MUST implement `serde::Deserialize`.
- `ErrorKind` MUST implement `serde::Serialize`.
- `ErrorKind` MUST implement `serde::Deserialize`.
- `OpError` MUST implement `Debug`.
- `OpError` MUST implement `Clone`.
- `OpError` MUST implement `PartialEq`.
- `OpError` MUST implement `Display`.
- `ErrorKind` MUST implement `Debug`.
- `ErrorKind` MUST implement `Clone`.
- `ErrorKind` MUST implement `PartialEq`.
- `ErrorKind` MUST implement `Display`.
- `OpError` MUST implement `std::error::Error`.
- `Display` for `OpError` MUST give the text `{code}: {message}`.
- `Display` for `ErrorKind` MUST give the wire spelling of the `ErrorKind` variant.
- The dependency requirement of `sc-command` on `sc-observability-types` MUST be the temporary exact requirement `=1.5.0` under ADR-RUN-0017.
- The type of the field `details` MUST be able to hold arbitrary JSON.
- The type of the field `details` MUST return arbitrary JSON unchanged when re-serialised ([REQ-CMD-0006](requirements.md)).
- `ErrorKind` MUST have a variant with the wire spelling `invalid_input`.
- `ErrorKind` MUST have a variant with the wire spelling `not_found`.
- `ErrorKind` MUST have a variant with the wire spelling `conflict`.
- `ErrorKind` MUST have a variant with the wire spelling `unavailable`.
- `ErrorKind` MUST have a variant with the wire spelling `internal`.
- The enum `ErrorKind` MUST carry the attribute `#[non_exhaustive]`.
- Deserialisation of an unrecognised `kind` string MUST fail.
- `ErrorKind::http_status_code` MUST return 400 for the variant with the wire spelling `invalid_input`.
- `ErrorKind::http_status_code` MUST return 404 for the variant with the wire spelling `not_found`.
- `ErrorKind::http_status_code` MUST return 409 for the variant with the wire spelling `conflict`.
- `ErrorKind::http_status_code` MUST return 503 for the variant with the wire spelling `unavailable`.
- `ErrorKind::http_status_code` MUST return 500 for the variant with the wire spelling `internal`.
- `ErrorKind` MUST be defined in `sc-command`.

**MUST NOT statements:**

- A serialised `OpError` MUST NOT contain a key other than `kind`, `code`, `message`, `details` and `suggested_action`.
- `OpError` MUST NOT implement `From<anyhow::Error>`.
- `OpError` MUST NOT have a constructor from `Box<dyn Error>`.
- The crate `sc-command` MUST NOT define its own error-code type.
- The mapping from `ErrorKind` to HTTP status MUST NOT be defined anywhere other than `ErrorKind::http_status_code`.
- `OpError` MUST NOT convert to `sc_observability_types::Diagnostic`.
- `OpError` MUST NOT convert from `sc_observability_types::Diagnostic`.

### Rationale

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

Definitions: The conversion is the implementation `impl<T> From<Result<T, OpError>> for Envelope<T>` of the crate `sc-command`, which lets a service result convert with `.into()`. `Envelope<T>` is the response envelope with the JSON keys `version`, `ok`, `data` and `error` ([REQ-CMD-0001](requirements.md)). `OpError` is the typed error ([REQ-CMD-0002](requirements.md)). `T` is the type parameter of `Envelope<T>`. A trait bound is a `where` clause or a `T: Trait` constraint on `T`. The envelope contract version is the value of the key `version` that [REQ-CMD-0001](requirements.md) fixes; the caller does not supply it. `value` is the content of an `Ok` input and `op_error` is the content of an `Err` input. Default features are the cargo features of `sc-command` that a build enables when it passes no `--features` flag.

**MUST statements:**

- The crate `sc-command` MUST provide the conversion with default features.
- The conversion of `Ok(value)` MUST give an envelope whose `ok` is `true`.
- The conversion of `Ok(value)` MUST give an envelope whose `data` is `value`.
- The conversion of `Ok(value)` MUST give an envelope whose `error` is null.
- The conversion of `Err(op_error)` MUST give an envelope whose `ok` is `false`.
- The conversion of `Err(op_error)` MUST give an envelope whose `data` is null.
- The conversion of `Err(op_error)` MUST give an envelope whose `error` is `op_error`.
- The conversion MUST set `version` to the crate's single envelope contract version.

**MUST NOT statements:**

- The conversion MUST NOT require any trait bound on `T`.
- The conversion MUST NOT alter `value`.
- The conversion MUST NOT alter `op_error`.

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

Definitions: The implementation is `impl<T: serde::Serialize> axum::response::IntoResponse for Envelope<T>` in the crate `sc-command`. `Envelope<T>` is the response envelope with JSON keys `version`, `ok`, `data`, `error` ([REQ-CMD-0001](requirements.md)). `T` is the type parameter of `Envelope<T>`. The `server` feature is the cargo feature `server` of `sc-command`. `into_response` is the method `IntoResponse::into_response` of the implementation ([NFR-CMD-0003](requirements.md)). The envelope is the `Envelope<T>` value that `into_response` is called on. The response is the HTTP response that `into_response` returns. A success envelope is an envelope whose `ok` is `true`. A failure envelope is an envelope whose `ok` is `false` and whose `error` is an `OpError`. `OpError` is the typed error with the fields `kind`, `code`, `message`, `details` and `suggested_action` ([REQ-CMD-0002](requirements.md)). `kind`, also written `error.kind`, is the `ErrorKind` field of `OpError` ([REQ-CMD-0002](requirements.md)). `ErrorKind` is the public enum of `sc-command` that is the type of `kind` ([REQ-CMD-0002](requirements.md)). `ErrorKind::InvalidInput`, `ErrorKind::NotFound`, `ErrorKind::Conflict`, `ErrorKind::Unavailable` and `ErrorKind::Internal` are variants of `ErrorKind`. `code` is the error code field of `OpError`, and `error.code` is the `code` of the `error` of an envelope. A JSON envelope is a JSON object with the keys `version`, `ok`, `data`, `error`.

The crate provides the implementation so that an axum 0.8 handler can declare `Envelope<T>` as its return type. The HTTP status rule is decided in this document; the design specifies that the conversion exists and does not specify the mapping. `ErrorKind::InvalidInput`, `ErrorKind::NotFound` and `ErrorKind::Conflict` are caller errors. `Unavailable` and `Internal` are internal errors.

**MUST statements:**

- When the `server` feature is enabled, the crate `sc-command` MUST provide the implementation.
- The body of the response MUST be the envelope serialised as JSON, identical as a JSON value to `serde_json::to_value(&envelope)`.
- The response MUST carry the header `Content-Type: application/json`.
- The response for a success envelope MUST have the HTTP status `200 OK`.
- The response for a failure envelope whose `kind` is `ErrorKind::InvalidInput` MUST have the HTTP status `400 Bad Request`.
- The response for a failure envelope whose `kind` is `ErrorKind::NotFound` MUST have the HTTP status `404 Not Found`.
- The response for a failure envelope whose `kind` is `ErrorKind::Conflict` MUST have the HTTP status `409 Conflict`.
- The response for a failure envelope whose `kind` is `ErrorKind::Unavailable` MUST have the HTTP status `503 Service Unavailable`.
- The response for a failure envelope whose `kind` is `ErrorKind::Internal` MUST have the HTTP status `500 Internal Server Error`.
- The HTTP status of the response for a failure envelope MUST be a pure function of `kind`, giving two errors with the same `kind` the same status whatever the `code` of each error.
- When serialising `T` fails, `into_response` MUST return a response with HTTP status 500.
- When serialising `T` fails, `into_response` MUST return a response whose body is a JSON envelope whose `error.code` is `ENVELOPE.SERIALIZATION`.

**MUST NOT statements:**

- `into_response` MUST NOT panic ([NFR-CMD-0003](requirements.md)).
- When the `server` feature is disabled, the crate `sc-command` MUST NOT contain the implementation.
- When the `server` feature is disabled, the crate `sc-command` MUST NOT reference axum.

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

Definitions: `sc-command` is the crate this record governs. The `server` feature is the cargo feature `server` of `sc-command`. `IntoMcp` is the public extension trait `sc_command::IntoMcp`. `into_mcp` is the one method of `IntoMcp`, and `into_mcp()` is a call of that method on a `Result<T, OpError>`. `T` is the type parameter of `Result<T, OpError>` and of `Envelope<T>`. `OpError` is the typed error ([REQ-CMD-0002](requirements.md)). `Envelope<T>` is the response envelope with the JSON keys `version`, `ok`, `data` and `error` ([REQ-CMD-0001](requirements.md)). The envelope is the `Envelope<T>` that `Envelope::<T>::from(result)` produces for the `Result<T, OpError>` that `into_mcp()` is called on ([REQ-CMD-0003](requirements.md)). The success envelope is the envelope whose `ok` is `true`, and the failure envelope is the envelope whose `ok` is `false`. The envelope JSON is the envelope serialised as JSON. `value` is the content of an `Ok` input and `op_error` is the content of an `Err` input. `CallToolResult` is the type `rmcp::model::CallToolResult`, whose rmcp version is the frozen Phase C identity (ADR-RUN-0203, update 2026-11-22). `McpError` is the name under which tool handlers import `rmcp::ErrorData`. `is_error` is the error flag of a `CallToolResult`. `structured_content` is the field of a `CallToolResult` that holds a JSON value. The axum conversion is the implementation of `axum::response::IntoResponse` for `Envelope<T>` ([REQ-CMD-0004](requirements.md)). A downstream crate is a crate that depends on `sc-command`.

```rust
pub trait IntoMcp {
    fn into_mcp(self) -> Result<CallToolResult, McpError>;
}
```

A tool declared `-> Result<CallToolResult, McpError>` can return
`into_mcp()` directly. The trait name `IntoMcp` is decided in this document;
the design fixes only the method name `into_mcp()` and its use on a
`Result<T, OpError>`.

Dispatch is static. `dyn IntoMcp` is not a supported API.

The error type of this signature is rmcp's, not an error enum of
`sc-command`, because rmcp dictates the signature of a `#[tool]` function.
This is the recorded exception to the repository rule that a fallible public
function returns the crate's own typed error enum
([NFR-RUN-0009](../requirements.md), restated for this crate in
[NFR-CMD-0003](requirements.md)).

Setting `is_error` to `Some(true)` exactly when the envelope's `ok` is
`false` is decided in this document. An `OpError` is not turned into
`Err(McpError)` because an MCP protocol error would hide the envelope from
the client.

Success uses `CallToolResult::structured`, so `is_error` is `Some(false)`.
Failure uses `CallToolResult::structured_error`, so `is_error` is
`Some(true)`.

**MUST statements:**

- When the `server` feature is enabled, the crate `sc-command` MUST export the public extension trait `sc_command::IntoMcp`.
- The trait `IntoMcp` MUST have one method, named `into_mcp`.
- When the `server` feature is enabled, the crate `sc-command` MUST implement `IntoMcp` for `Result<T, OpError>` where `T: serde::Serialize`.
- The method `into_mcp` MUST have the return type `Result<CallToolResult, McpError>`.
- The type `CallToolResult` in the return type of `into_mcp` MUST be `rmcp::model::CallToolResult` from rmcp 3.9.0 (ADR-RUN-0203, update 2026-11-22).
- The type `McpError` in the return type of `into_mcp` MUST be `rmcp::ErrorData`.
- The crate `sc-command` MUST re-export `rmcp::ErrorData` as `sc_command::McpError`.
- The trait `IntoMcp` MUST be sealed by a private supertrait.
- The trait `IntoMcp` MUST require `Sized`.
- `Result<T, OpError>` MUST be the only implementation of `IntoMcp`.
- The method `into_mcp` MUST take `self` by value.
- A downstream crate MUST be able to call the method `into_mcp`.
- `into_mcp()` MUST first form the same envelope that `Envelope::<T>::from(result)` produces ([REQ-CMD-0001](requirements.md) and [REQ-CMD-0003](requirements.md)).
- `into_mcp()` MUST place the envelope, as JSON, in the content of the returned `CallToolResult`.
- `into_mcp()` on `Ok(value)` MUST return `Ok(CallToolResult)`.
- `into_mcp()` on `Ok(value)` MUST return a `CallToolResult` whose content is the success envelope.
- `into_mcp()` on `Ok(value)` MUST return a `CallToolResult` whose `is_error` is not `Some(true)`.
- `into_mcp()` on `Err(op_error)` MUST return `Ok(CallToolResult)`.
- `into_mcp()` on `Err(op_error)` MUST return a `CallToolResult` whose content is the failure envelope.
- `into_mcp()` on `Err(op_error)` MUST return a `CallToolResult` whose `is_error` is `Some(true)`.
- The envelope JSON delivered through MCP MUST equal, as a JSON value, the body the axum conversion produces for the same `Result<T, OpError>` ([REQ-CMD-0004](requirements.md)).
- The returned `CallToolResult` MUST carry the envelope as one text content item holding the JSON string.
- The returned `CallToolResult` MUST carry the envelope as `structured_content`.
- `into_mcp()` on `Ok(value)` MUST use `CallToolResult::structured`.
- `into_mcp()` on `Err(op_error)` MUST use `CallToolResult::structured_error`.
- `into_mcp()` MUST return `Err(McpError)` only when serialising the envelope fails.
- The `Err(McpError)` that `into_mcp()` returns MUST be `ErrorData::internal_error`.
- The data of the `Err(McpError)` that `into_mcp()` returns MUST carry the code `ENVELOPE.SERIALIZATION`.

**MUST NOT statements:**

- A downstream crate MUST NOT be able to implement the trait `IntoMcp`.
- `into_mcp()` MUST NOT turn an `OpError` from the service into `Err(McpError)`.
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

Definitions: The round trip is deserialising a JSON response envelope into `sc_command::Envelope<T>` and serialising that value again. The input is the JSON response envelope that the round trip deserialises. The output is the JSON value that the round trip serialises. The envelope is the object with keys `version`, `ok`, `data`, `error` ([REQ-CMD-0001](requirements.md)). `T` is the type parameter of `Envelope<T>`. Equal means `serde_json::Value` equality: same keys, same values, same `null`s; key order and whitespace are not compared. The success case is an envelope whose `ok` is `true` and the failure case is an envelope whose `ok` is `false` ([REQ-CMD-0001](requirements.md)). `OpError` is the typed error ([REQ-CMD-0002](requirements.md)). `details` is the structured-context field of `OpError` ([REQ-CMD-0002](requirements.md)), and `error.details` is that field inside the envelope key `error`. The version constant is the contract version value that the constructors of an `sc-command` build stamp into `version` ([REQ-CMD-0001](requirements.md)). The CLI is the program whose `--json` flag prints the envelope it received from the daemon.

This requirement does not cover a typed `T` that ignores unknown fields:
deserialising into `Envelope<Widget>` legitimately drops fields `Widget`
does not declare. A CLI that must print the response unchanged deserialises
into `Envelope<serde_json::Value>`.

**MUST statements:**

- The round trip MUST produce an output equal to the input.
- The round trip with `T = serde_json::Value` MUST produce an output equal to the input for arbitrary JSON inside `data`, including fields the CLI has no struct for.
- The round trip MUST produce an output equal to the input for arbitrary JSON inside `error.details`, whatever `T` is.
- The type of `details` MUST preserve arbitrary JSON.
- A key whose value is `null` in the input (`error` in the success case, `data` in the failure case) MUST be present with the value `null` in the output.
- The `version` value in the output MUST be the value read from the input, not the version constant of the `sc-command` build doing the printing.

**MUST NOT statements:**

- The round trip MUST NOT drop from the output a key whose value is `null` in the input.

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

## REQ-CMD-0007: `OpError` remediation, `suggested_action` on the wire, and `OpError::from_transport_strings`

2026-12-03: split from [REQ-CMD-0002](requirements.md). Every statement below
was a statement of REQ-CMD-0002 and is unchanged; REQ-CMD-0002 keeps the
`OpError` type, its five wire keys, its traits and `ErrorKind`.

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `OpError` is the public type `sc_command::OpError`, the error half of the response envelope `Envelope<T>` ([REQ-CMD-0001](requirements.md)) and the error type service functions return in `Result<T, OpError>`. The wire is the JSON that `OpError` serialises to and deserialises from. A serialised `OpError` is the JSON object that serialising an `OpError` gives. `ErrorKind` is the enum `sc_command::ErrorKind`, the type of the coarse error category `kind`. `Remediation` is the type `sc_observability_types::Remediation`, whose variant `Remediation::Recoverable` holds a list of recovery steps and whose variant `Remediation::NotRecoverable` holds a justification. `RecoverableSteps` is the type `sc_observability_types::RecoverableSteps`. A recovery step is one text entry of the step list of a `Remediation::Recoverable`. A one-step `Recoverable` is a `Remediation::Recoverable` whose step list has exactly one step. A suggestion is the recovery text a caller supplies when it builds an `OpError`. Structured remediation is remediation that `OpError` carries or is built from as a structure and not as a plain string. A parallel remediation type is a type defined in `sc-command` that does the job of `Remediation` or `RecoverableSteps`. The tagged `Remediation` object is the JSON object form of a `Remediation` value. The wire `details` value is the value of the key `details` of a serialised `OpError`. `OpError::from_transport_strings` is the function of `OpError` that builds an `OpError` from the plain strings `code`, `endpoint`, `cause` and `suggested_action`. A placeholder application name is a stand-in application name that the crate, not the caller, supplies.

An `OpError` built with the suggestion `run my-app daemon start` serialises with
`"suggested_action": "run my-app daemon start"`. The design's only example
shows a plain string.

A not-recoverable justification is not an instruction on
`suggested_action`. Multi-step lists and `NotRecoverable` do not round-trip as
the same Rust value. In `OpError::from_transport_strings` the argument
`suggested_action` is the caller's already-rendered recovery text.

**MUST statements:**

- When a suggestion is supplied, `suggested_action` MUST serialise as a JSON string equal to the text supplied.
- When `OpError` carries or is built from structured remediation, that structure MUST be `sc_observability_types::Remediation` or `sc_observability_types::RecoverableSteps`.
- Serialisation of an `OpError` whose remediation is `Remediation::NotRecoverable` MUST copy the justification into the wire `details` value under the key `justification`.
- A `Remediation::Recoverable` whose first recovery step is non-empty MUST serialise `suggested_action` as a JSON string equal to that first recovery step.
- A `Remediation::Recoverable` with an empty step list MUST serialise `suggested_action` as JSON `null`.
- A `Remediation::Recoverable` with an empty first step MUST serialise `suggested_action` as JSON `null`.
- A `Remediation::NotRecoverable` MUST serialise `suggested_action` as JSON `null`.
- Deserialisation of a `suggested_action` that is a non-empty string MUST build a one-step `Recoverable`.
- Deserialisation of a `suggested_action` that is JSON `null` MUST build `None`.
- Deserialisation of a `suggested_action` that is `""` MUST build `None`.
- `OpError::from_transport_strings` MUST map the plain strings `code`, `endpoint`, `cause` and `suggested_action` into an `OpError`.
- `OpError::from_transport_strings` MUST select `ErrorKind::Unavailable` when the code is `DAEMON.NOT_RUNNING`.
- `OpError::from_transport_strings` MUST select the message `the daemon is not running` when the code is `DAEMON.NOT_RUNNING`.
- `OpError::from_transport_strings` MUST select `ErrorKind::Internal` when the code is any code other than `DAEMON.NOT_RUNNING`.
- `OpError::from_transport_strings` MUST select the message `transport failure {code} at {endpoint}: {cause}` when the code is any code other than `DAEMON.NOT_RUNNING`.
- `OpError::from_transport_strings` MUST leave remediation unset when the argument `suggested_action` is `None`.
- `OpError::from_transport_strings` MUST leave remediation unset when the argument `suggested_action` is text that is empty after trimming.
- `OpError::from_transport_strings` MUST store the argument `endpoint` in `details`.
- `OpError::from_transport_strings` MUST store the argument `cause` in `details`.

**MUST NOT statements:**

- When a suggestion is supplied, `suggested_action` MUST NOT serialise as a JSON object.
- The crate `sc-command` MUST NOT define a parallel remediation type.
- Serialisation of an `OpError` whose remediation is not `Remediation::NotRecoverable` MUST NOT insert `justification` into the wire `details` value.
- A serialised `OpError` MUST NOT contain any recovery step after the first recovery step.
- A `Remediation::Recoverable` with an empty step list MUST NOT serialise `suggested_action` as `""`.
- A `Remediation::Recoverable` with an empty first step MUST NOT serialise `suggested_action` as `""`.
- A `Remediation::NotRecoverable` MUST NOT serialise `suggested_action` as `""`.
- `suggested_action` MUST NOT serialise as the tagged `Remediation` object.
- `OpError::from_transport_strings` MUST NOT need a dependency of `sc-command` on `sc-transport`.
- The crate `sc-command` MUST NOT emit a placeholder application name.

### Rationale

`suggested_action` is what lets an agent recover without a human. Taking any
structured remediation from `sc-observability-types`, the crate the SC logging
stack already uses for it, keeps one definition to maintain.
`suggested_action` is a plain string on the wire because that is the form
the CLI's `DAEMON.NOT_RUNNING` error is specified in
([REQ-RUN-0202](../requirements.md)) and the simplest form for an agent to
act on.

### Success Criteria

1. The unit test of [REQ-CMD-0002](requirements.md) criterion 1 asserts that
   an `OpError` built with the suggestion `run my-app daemon start`
   serialises `suggested_action` as the JSON string
   `"run my-app daemon start"`.
2. Inspection of `crates/sc-command/src`: no type defined there duplicates
   `Remediation` or `RecoverableSteps` ([REQ-CMD-0002](requirements.md)
   criterion 6).
3. The unit test of [REQ-CMD-0002](requirements.md) criterion 7 asserts that
   an `OpError` with no suggestion serialises `suggested_action` as JSON
   `null`.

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

Definitions: `sc-command` is the crate whose manifest is `crates/sc-command/Cargo.toml`. The manifest is the file `crates/sc-command/Cargo.toml`. The `server` feature is the cargo feature of `sc-command` named `server`. The `default` feature list is the list of cargo features that the manifest names under `default`. Default features are the cargo features of `sc-command` that a build enables when it passes no `--features` flag. `--features server` is a build of `sc-command` that passes the cargo flag `--features server`. A direct non-dev dependency is a crate that `sc-command` depends on directly and that is not a dev-dependency. `Envelope<T>` is the response envelope type ([REQ-CMD-0001](requirements.md)). `OpError` is the typed error ([REQ-CMD-0002](requirements.md)). `ErrorKind` is the public enum that is the type of the `kind` field of `OpError` ([REQ-CMD-0002](requirements.md)). `From<Result<T, OpError>> for Envelope<T>` is the conversion from a service result to an envelope ([REQ-CMD-0003](requirements.md)). `impl IntoResponse for Envelope<T>` is the axum response conversion ([REQ-CMD-0004](requirements.md)). `IntoMcp::into_mcp` is the conversion to an rmcp `CallToolResult` ([REQ-CMD-0005](requirements.md)). Gated code is code gated by `#[cfg(feature = "server")]`.

`serde_json` is required because `details` holds arbitrary JSON.

This item is the owner of the list of third-party crates `sc-command` may
depend on. The repository-level boundary table
([REQ-RUN-0005](../requirements.md)) refers to this item for that list and
owns only the workspace-internal and forbidden edges, which are restated for
this crate in [NFR-CMD-0002](requirements.md).

Dev-dependencies are outside this rule: tests of the `server` feature may
use axum and rmcp.

**MUST statements:**

- The manifest MUST declare the dependency `axum` with `optional = true`.
- The manifest MUST declare the dependency `rmcp` with `optional = true`.
- The dependency `axum` of `sc-command` MUST be enabled only by a cargo feature named `server`.
- The dependency `rmcp` of `sc-command` MUST be enabled only by a cargo feature named `server`.
- The crate `sc-command` MUST compile with default features.
- The crate `sc-command` MUST provide `Envelope<T>` with default features.
- The crate `sc-command` MUST provide `OpError` with default features.
- The crate `sc-command` MUST provide `ErrorKind` with default features.
- The crate `sc-command` MUST provide `From<Result<T, OpError>> for Envelope<T>` with default features.
- With default features the direct non-dev dependencies of `sc-command` MUST include `serde`.
- With default features the direct non-dev dependencies of `sc-command` MUST include `serde_json`.
- With default features the direct non-dev dependencies of `sc-command` MUST include `sc-observability-types` at temporary exact `=1.5.0` (ADR-RUN-0017).
- With `--features server` the direct non-dev dependencies of `sc-command` MUST include every direct non-dev dependency that `sc-command` has with default features.
- With `--features server` the direct non-dev dependencies of `sc-command` MUST include `axum` 0.8.9.
- With `--features server` the direct non-dev dependencies of `sc-command` MUST include `rmcp` `~3.9` (frozen resolved identity 3.9.0).
- The dependency `axum` of `sc-command` MUST be declared with `default-features = false`.
- With `--features server` the crate `sc-command` MUST provide `impl IntoResponse for Envelope<T>`.
- With `--features server` the crate `sc-command` MUST provide the `IntoMcp::into_mcp` conversion.
- Every `use`, type or function of `sc-command` that names axum or rmcp MUST be inside gated code.

**MUST NOT statements:**

- The `default` feature list of `sc-command` MUST NOT contain the `server` feature.
- With default features the direct non-dev dependencies of `sc-command` MUST NOT include any crate other than `serde`, `serde_json` and `sc-observability-types`.
- With `--features server` the direct non-dev dependencies of `sc-command` MUST NOT include any crate other than `serde`, `serde_json`, `sc-observability-types`, `axum` and `rmcp`.

### Rationale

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

Definitions: `sc-command` is the crate whose manifest is `crates/sc-command/Cargo.toml`. A sibling crate is any other crate of this workspace. `sc-observability-types` is a published crate. `sc-observability` is the logging runtime crate. `sc-observability-otlp` is the OTel export crate of `sc-observability`. The logging crates are `sc-observability` and `sc-observability-otlp`. `server` is a cargo feature of `sc-command` ([NFR-CMD-0001](requirements.md)). A feature combination is a set of cargo features of `sc-command`. The temporary pin is the exact version requirement `=1.5.0` on `sc-observability-types`. The ADR-RUN-0017 bridge is the temporary arrangement that ADR-RUN-0017 sets. `forbidden_edges` is the list in `boundaries/sc-command/sc-command.toml` that names the forbidden edges of `sc-command` ([REQ-RUN-0005](../requirements.md)). A forbidden edge is an edge that `forbidden_edges` lists. `allowed_dependents` is the boundary setting of `sc-command` that names the crates that may depend on `sc-command`.

`cargo tree` enforces the logging crates and the sibling crates. `sc-observability-types` is an allowed dependency and is not a forbidden edge. sc-lint 0.8.0 rejects a forbidden edge whose target is not a workspace member, so `forbidden_edges` does not name `sc-observability` or `sc-observability-otlp`. `sc-config`, `sc-transport`, `sc-runtime`, and `sc-runtime-db-sqlite` are workspace members, so `forbidden_edges` lists those edges. Cargo.toml inspection and `cargo tree` still enforce the sibling edges. The `allowed_dependents` value is temporary under ADR-RUN-0017; command remains a leaf. The third-party crates `sc-command` may depend on are listed in [NFR-CMD-0001](requirements.md). `sc-lint lint sc-boundary` checks inter-crate edges and the public facade list only; it has no cargo-feature key, so the feature-conditional dependencies on axum and rmcp are checked with `cargo tree`.

**MUST statements:**

- In every feature combination, including `server`, `sc-command` MUST depend on the published crate `sc-observability-types` at exact `=1.5.0` during the ADR-RUN-0017 bridge.
- When the actual upstream capability is consumed, the temporary pin MUST be removed from `sc-command`.
- The `forbidden_edges` list in `boundaries/sc-command/sc-command.toml` MUST list the edge to `sc-config` ([REQ-RUN-0005](../requirements.md)).
- The `forbidden_edges` list in `boundaries/sc-command/sc-command.toml` MUST list the edge to `sc-transport` ([REQ-RUN-0005](../requirements.md)).
- The `forbidden_edges` list in `boundaries/sc-command/sc-command.toml` MUST list the edge to `sc-runtime` ([REQ-RUN-0005](../requirements.md)).
- The `forbidden_edges` list in `boundaries/sc-command/sc-command.toml` MUST list the edge to `sc-runtime-db-sqlite` ([REQ-RUN-0005](../requirements.md)).
- The `allowed_dependents` setting of `sc-command` MUST temporarily be `sc-runtime` plus `sc-cron` under ADR-RUN-0017.

**MUST NOT statements:**

- In every feature combination, including `server`, `sc-command` MUST NOT depend on any other crate of this workspace: `sc-config`, `sc-transport` or `sc-runtime`.
- In every feature combination, including `server`, `sc-command` MUST NOT depend, directly or transitively, on the crate `sc-observability`.
- In every feature combination, including `server`, `sc-command` MUST NOT depend, directly or transitively, on the crate `sc-observability-otlp`.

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

Definitions: `sc-command` is the crate whose source is `crates/sc-command/src`. `Envelope<T>` is the response envelope of `sc-command` ([REQ-CMD-0001](requirements.md)). `OpError` is the typed error of `sc-command` ([REQ-CMD-0002](requirements.md)). `T` is the type parameter of `Envelope<T>`. Test code is the `#[cfg(test)]` modules and `crates/sc-command/tests/`. Non-test code is code that is not test code. The panic rule is the repository-wide rule owned by [NFR-RUN-0009](../requirements.md) that forbids `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!` and panicking `[]` indexing, reachable from a public function, in non-test code. `into_response` is `IntoResponse::into_response` of axum for `Envelope<T>` ([REQ-CMD-0004](requirements.md)). `into_mcp` is `sc_command::IntoMcp::into_mcp` ([REQ-CMD-0005](requirements.md)). `CallToolResult` is `rmcp::model::CallToolResult` ([REQ-CMD-0005](requirements.md)). `McpError` is rmcp's `ErrorData`, imported as `McpError`. A conversion failure is a failure inside a conversion, in particular a `T` whose `Serialize` implementation returns an error.

The ban on panics covers constructors of `Envelope<T>` and `OpError`, `From<Result<T, OpError>> for Envelope<T>`, the serde implementations, `IntoResponse::into_response` for `Envelope<T>`, and `IntoMcp::into_mcp`.

The panic rule is owned by [NFR-RUN-0009](../requirements.md) and applies to `crates/sc-command/src` unchanged. Test code is exempt. This item adds only the `sc-command`-specific points.

The same repository rule requires a fallible public function to return `Result<T, E>` where `E` is a typed error enum owned by the crate (`ConfigError`, `TransportError` and `RuntimeError` in the other three crates). It applies to errors a crate itself originates, and it is decided in this document for `sc-command` (the design states it for `sc-config` only). Two `sc-command` signatures are the recorded exception, because a third-party crate dictates them: `sc_command::IntoMcp::into_mcp` returns `Result<CallToolResult, McpError>` with rmcp's `ErrorData` (imported as `McpError`), which is what an rmcp `#[tool]` function must return; and axum's `IntoResponse::into_response` is infallible.

**MUST statements:**

- A conversion failure MUST surface as a returned value.
- `into_response` MUST return HTTP 500 for a conversion failure.
- `into_response` MUST return the code `ENVELOPE.SERIALIZATION` for a conversion failure.
- `into_mcp` MUST return `Err(McpError)` for a conversion failure.
- `sc_command::IntoMcp::into_mcp` MUST return `Result<CallToolResult, McpError>`.
- `into_mcp` MUST be the only fallible public function that this document requires of `sc-command`.

**MUST NOT statements:**

- A public function of `sc-command` MUST NOT panic on any caller input.
- A public method of `sc-command` MUST NOT panic on any caller input.
- A public trait implementation of `sc-command` MUST NOT panic on any caller input.
- Non-test code in `crates/sc-command/src` MUST NOT contain `unwrap` reachable from a public function.
- Non-test code in `crates/sc-command/src` MUST NOT contain `expect` reachable from a public function, other than the fixed `ServiceName::new("noop")` invariant that ADR-RUN-0017 allows under the 2026-10-31 exception.
- Non-test code in `crates/sc-command/src` MUST NOT contain `panic!` reachable from a public function.
- Non-test code in `crates/sc-command/src` MUST NOT contain `unreachable!` reachable from a public function.
- Non-test code in `crates/sc-command/src` MUST NOT contain `todo!` reachable from a public function.
- Non-test code in `crates/sc-command/src` MUST NOT contain `unimplemented!` reachable from a public function.
- Non-test code in `crates/sc-command/src` MUST NOT contain panicking `[]` indexing reachable from a public function.
- A comment MUST NOT exempt non-test code in `crates/sc-command/src` from the panic rule.
- Version v0.1 of `sc-command` MUST NOT add an `sc-command` error enum.
- A function required by [REQ-CMD-0001](requirements.md) through [REQ-CMD-0006](requirements.md) MUST NOT originate an error other than through serde or rmcp.

### Rationale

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
