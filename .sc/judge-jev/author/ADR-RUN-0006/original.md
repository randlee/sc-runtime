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

