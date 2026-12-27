## NFR-RUN-0009: Library errors are values

**Status:** Active
**Version:** 0.3.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, [ADR-RUN-0006](architecture.md)):
every published sc-runtime crate declares its error codes once with
`sc_error::error_codes!` (crate `sc-error`, ANC-004), and that generated enum
is the crate's one error enum, replacing its hand-written error type. Errors
cross crate boundaries as `sc_error::Error` through `?`, with no conversion
code between crates. The scope widens to every published sc-runtime crate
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
public API of every published sc-runtime crate: `sc-command`, `sc-storage`,
`sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`,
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

**Error rule.** Every public operation of a published sc-runtime crate that
can fail MUST return `Result<T, E>`, where `E` is either the crate's
generated error enum or `sc_error::Error`. A crate's generated error enum is
the one enum its single `sc_error::error_codes!` invocation declares; the
crate defines no other error enum or struct. An error from another published
sc-runtime crate passes on through `?` into `sc_error::Error`, with no
`From` implementation and no `map_err` between two crates' error types.

A public API MUST NOT return an opaque error type such as `anyhow::Error` or
`Box<dyn std::error::Error>`; the error rule already excludes them, and
`sc_error::Error` is not opaque because it carries a stable code.

Recorded exception: a signature dictated by a third-party trait or macro
contract keeps the types that contract requires. There are two.
`sc_command::IntoMcp::into_mcp` returns
`Result<CallToolResult, McpError>`, where `McpError` is `rmcp`'s error type,
because an `rmcp` `#[tool]` function must return that type. The
`axum::response::IntoResponse` implementation for `Envelope<T>` is
infallible, because `into_response` returns a `Response`, not a `Result`.
Neither is an error the crate itself originates.

**Errors returned by a service function.** When a service function returns an
error and that error crosses a process boundary (daemon to CLI, daemon to MCP
client), it MUST be an `OpError` from `sc-command` inside the response
envelope, carrying a stable `code` and the other keys defined by
[REQ-CMD-0002](sc-command/requirements.md). The criteria for this paragraph
are those of [REQ-RUN-0203](requirements.md) (REST, MCP and CLI `--json`
return the same envelope); they are not repeated here.

Open question: whether a response the framework produces before any service
function runs is an envelope is not decided
([REQ-RUN-0203](requirements.md) owns the question). Such responses are: an
`axum` response for an unknown route, an `axum` rejection of a body that
fails to deserialise, and an `rmcp` protocol error, which reaches the MCP
client as `Err(McpError)`. Nothing in this item asserts that they are
`OpError` values.

**MUST NOT statements:**

- Code reachable from a public function of a published sc-runtime crate MUST NOT use a banned panic construct.
- A published sc-runtime crate MUST NOT contain code that converts another published sc-runtime crate's error type into its own error type.

**MUST statements:**

- Every public function of a published sc-runtime crate that can fail MUST return `Result<T, E>`, where `E` is that crate's generated error enum or `sc_error::Error`.
- A service function error that crosses a process boundary MUST reach the client as an `OpError` inside the envelope.

### Rationale

These crates run inside long-lived daemons and inside CLIs driven by agents.
A panic in a daemon is an outage. A panic in a CLI is a failure no agent can
parse or recover from, where a typed error with a code and a suggested action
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
3. Inspection of the public API of each published sc-runtime crate: every
   fallible public function returns `Result<_, E>` with `E` equal to that
   crate's generated error enum or `sc_error::Error`, and the crate's source
   contains exactly one `sc_error::error_codes!` invocation.
4. Inspection of the public API of `sc-command`: the only public signatures
   that name an error type outside criterion 3 are
   `IntoMcp::into_mcp` (returning `McpError`) and the infallible
   `IntoResponse` implementation.
5. In all published sc-runtime crates no public signature names `anyhow::Error` or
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
   [NFR-TRN-0004](sc-transport/requirements.md),
   [NFR-CMD-0003](sc-command/requirements.md),
   [NFR-RT-0004](sc-runtime/requirements.md)) references this item and does
   not restate a different list of banned constructs or a weaker rule.
8. Review of `crates/*/src` finds no `impl From<` and no `map_err` whose
   source type is an error type of another published sc-runtime crate.

