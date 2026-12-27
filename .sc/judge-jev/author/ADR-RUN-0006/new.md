## ADR-RUN-0006: Library errors are typed values; no public panics

**2026-12-27 amendment:** Amended 2026-12-27 (owner, phase-m, ANC-002):
every published sc-runtime crate declares its error codes once with
`sc_error::error_codes!` (crate `sc-error`, minimum version 0.2.0, no upper
bound, ANC-004); that generated enum is the crate's one error enum, replacing
its hand-written error type, and errors cross crate boundaries as
`sc_error::Error` through `?`, with no conversion code between crates. The
scope is every published sc-runtime crate (ANC-006). Point 1 is restated,
point 6 is added, the `sc-command` enum OPEN is closed, and the
no-public-panics decision (point 3) is unchanged.

**2026-10-31 bounded amendment:** [ADR-RUN-0017](#adr-run-0017-initial-release-observability-shim)
records the fixed-literal Noop invariant, foreign EventError signature and
application-only try_log unwind dispositions; all other panic/error rules below apply.

**Status:** Active  
**Decision Date:** 2026-09-19  
**Source:** sc-runtime design, 2026-09-19: stated by the owner for `sc-config` only. The `sc-error` decision of points 1 and 6: owner (Rand), 2026-12-27, phase-m anchors ANC-001, ANC-002, ANC-004 and ANC-006 (docs/plans/phase-m/anchors.json). Extending the rule to `sc-transport`, `sc-command` and `sc-runtime`, the one-enum-per-crate rule and the banned-construct list are decided in this document  

### Context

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

1. Every fallible public function in a published sc-runtime crate
   (`sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`,
   `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`,
   `sc-transport`, `sc-runtime` and `sc-runtime-desktop`) MUST return
   `Result<T, E>`, where `E` is either the crate's one error enum, generated
   by its single `sc_error::error_codes!` invocation, or `sc_error::Error`.
   The generated enum replaces the crate's hand-written error type
   (`ConfigError` in `sc-config`, `TransportError` in `sc-transport`,
   `RuntimeError` in `sc-runtime`, and the like). The design states the typed
   rule for `sc-config`; for the other crates it is decided in this
   document, and the use of `sc-error` is the owner's decision (ANC-002).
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
6. An error from another published sc-runtime crate MUST pass on as
   `sc_error::Error` through `?`. No crate contains a `From` implementation
   or a `map_err` between two sc-runtime crates' error types. Each crate
   depends on `sc-error` directly with a minimum version of 0.2.0 and no
   upper bound (ANC-004).

Closed 2026-12-27 (ANC-002): the former OPEN on whether `sc-command` needs an
error enum of its own. It declares its codes with `sc_error::error_codes!`
like every other crate; `into_mcp` stays covered by point 2.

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

