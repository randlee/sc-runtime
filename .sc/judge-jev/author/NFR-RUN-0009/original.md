## NFR-RUN-0009: Library errors are values

**Status:** Active
**Version:** 0.2.0
**Last Updated:** 2026-12-23

### Requirement Statement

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
public API of the library crates `sc-config`, `sc-transport`,
`sc-command`, `sc-runtime`, and, from the 2026-10-25 amendment,
`sc-runtime-db-sqlite` and `sc-cron`, and, from the 2026-12-23 phase-l
amendment, `sc-script`. Each crate's own non-functional requirement
references this item and adds only strictness specific to that crate. The
decision is recorded in [ADR-RUN-0006](architecture.md).

The sc-runtime design states the rule ("discriminated union; no panics") for
`sc-config` only. Extending it to `sc-transport`, `sc-command` and
`sc-runtime`, the rule of one error enum per crate, the ban on opaque error
types, and the list of banned constructs below are decided in this document.

**Panic rule.** No public function or method may panic because of the input a
caller passes or because of the state of the environment. Environment state
includes a missing or unreadable file, malformed JSON, an unset or malformed
environment variable, an endpoint nobody is listening on, a lock already held
by another process, and a failed bind.

Code reachable from a public function MUST NOT use any of: `unwrap`,
`expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, panicking `[]`
indexing. There is no exception for a use that carries a comment saying why
it cannot fail. Test code is exempt.

**Error rule.** Every public operation that can fail with an error the crate
itself originates MUST return `Result<T, E>`, where `E` is a typed error enum
owned by that crate, with one enum per crate:

| Crate | Error enum |
|---|---|
| `sc-config` | `ConfigError` |
| `sc-transport` | `TransportError` |
| `sc-runtime` | `RuntimeError` |
| `sc-runtime-db-sqlite` | `SqliteWriterError` |
| `sc-cron` | `CronError` |
| `sc-script` | `ScriptError` |
| `sc-command` | undecided; see the OPEN below |

A public API MUST NOT return an opaque error type such as `anyhow::Error` or
`Box<dyn std::error::Error>`.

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

Open question: whether `sc-command` needs an error enum of its own is not decided.
Its one fallible public function known so far is `into_mcp`, which is covered
by the exception above.  
Open question: whether a response the framework produces before any service
function runs is an envelope is not decided
([REQ-RUN-0203](requirements.md) owns the question). Such responses are: an
`axum` response for an unknown route, an `axum` rejection of a body that
fails to deserialise, and an `rmcp` protocol error, which reaches the MCP
client as `Err(McpError)`. Nothing in this item asserts that they are
`OpError` values.

**MUST NOT statements:**

- Code reachable from a public function of a scoped library crate MUST NOT use a banned panic construct.
- A public function of a scoped library crate MUST NOT return an opaque error type.

**MUST statements:**

- Every public function of a scoped library crate that can fail with an error the crate originates MUST return `Result<T, E>`, where `E` is that crate's enum in the error-enum table.
- A service function error that crosses a process boundary MUST reach the client as an `OpError` inside the envelope.

### Rationale

These crates run inside long-lived daemons and inside CLIs driven by agents.
A panic in a daemon is an outage. A panic in a CLI is a failure no agent can
parse or recover from, where a typed error with a code and a suggested action
lets it branch. One owner for the rule keeps the four crates from drifting
into four different lists of banned constructs.

### Success Criteria

1. `grep -rn "unwrap()\|\.expect(\|panic!\|unreachable!\|todo!\|unimplemented!"
   crates/*/src` prints no line outside `#[cfg(test)]` code, or each
   remaining match is shown by review to be unreachable from every public
   function. A comment on the line is not such a showing.
2. Review of `crates/*/src` finds no `[]` index expression on a slice, `Vec`,
   string or map that is reachable from a public function and can panic;
   `get` or pattern matching is used.
3. Inspection of the public API of `sc-config`, `sc-transport`,
   `sc-runtime` and `sc-script`: every fallible public function returns
   `Result<_, E>` with `E` equal to `ConfigError`, `TransportError`,
   `RuntimeError` and `ScriptError` respectively.
4. Inspection of the public API of `sc-command`: the only public signatures
   that name an error type not defined in `sc-command` are
   `IntoMcp::into_mcp` (returning `McpError`) and the infallible
   `IntoResponse` implementation. Once the `sc-command` enum question above
   is decided: any other fallible public function returns that enum, or none
   exists.
5. In all four crates no public signature names `anyhow::Error` or
   `Box<dyn Error>`
   (`grep -rn "anyhow::Error\|Box<dyn .*Error" crates/*/src` prints no line
   in a `pub` signature).
6. Each crate has tests that pass bad input or a bad environment to its
   public functions (at least: missing file, malformed JSON, unreachable
   endpoint, lock already held, as applicable to the crate) and assert the
   specific `Err` variant returned.
7. Each crate's non-functional requirement on errors and panics
   ([NFR-CFG-0001](sc-config/requirements.md),
   [NFR-TRN-0004](sc-transport/requirements.md),
   [NFR-CMD-0003](sc-command/requirements.md),
   [NFR-RT-0004](sc-runtime/requirements.md)) references this item and does
   not restate a different list of banned constructs or a weaker rule.

