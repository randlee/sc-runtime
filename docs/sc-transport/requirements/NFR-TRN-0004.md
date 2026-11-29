# Non-Functional Requirement: `sc-transport` returns `TransportError`, never panics

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## NFR-TRN-0004: `sc-transport` returns `TransportError`, never panics

**Status:** Active  

### Requirement Statement

Definitions: An opaque error type is an error type whose variants a caller
cannot branch on.

Public functions return the `TransportError` enum only.
`TransportCause` is the `cause` payload and the `Error::source` value. It
is not a function's `Err` type.

The rule is owned by [NFR-RUN-0009](../../requirements.md), which applies to
every library crate of the workspace; this item applies it to
`sc-transport` and adds no exception. The sc-runtime design states the rule
for `sc-config` only; applying it to `sc-transport` is decided in this
document. A comment does not make a use of a banned construct acceptable.

No public function or method may panic because of caller input (for example
an unparseable endpoint string or a missing path) or because of environment
state (for example a missing directory, a refused connection or an
unreadable environment variable).

Every variant, its stable code, its cause payload, and its recovery are the
error-inventory table in [ADR-TRN-0001](../adr/ADR-TRN-0001.md). The variants are
`InvalidName`, `InvalidEndpoint`, `MissingTcpPort`,
`InstanceRootUnavailable`, `DaemonNotRunning`, `ResponseDecode`, `TimedOut`,
`Request`, `Bind`, `EndpointBusy`, and `NotASocket`.

**MUST statements:**

- Every public function and method of the crate `sc-transport` that can fail
  MUST return `Result<T, TransportError>`, where `TransportError` is one
  public `enum` defined in this crate.

**MUST NOT statements:**

- Non-test code of `sc-transport` MUST NOT use any of the following where it
  is reachable from a public function: `unwrap`, `expect`, `panic!`,
  `unreachable!`, `todo!`, `unimplemented!`, panicking `[]` indexing.
- Public signatures MUST NOT use opaque error types such as `anyhow::Error`
  or `Box<dyn std::error::Error>`.

### Rationale

The crate runs inside long-lived daemons and inside CLIs driven by agents. A
panic there is an outage, or a failure no caller can parse. A typed enum lets
callers branch on the variant, and lets a generated `main.rs` turn errors
into exit codes. The same rule applies to every library crate in the
workspace: public APIs return `Result<T, E>` with one typed error enum per
crate ([ADR-RUN-0006](../../architecture.md)).

### Success Criteria

1. Inspection of the public API (`cargo doc -p sc-transport --all-features`)
   shows every fallible function returns `Result<_, TransportError>` and no
   signature mentions `anyhow` or `Box<dyn Error>`.
2. Inspection of non-test code in `crates/sc-transport/src` finds none of
   `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`,
   panicking `[]` indexing, reachable from a public function.
3. For each `TransportError` variant there is at least one test that
   triggers it and matches on that variant.
4. A test passes an unparseable endpoint value to the resolver and asserts
   `Err`; a test binds in a directory that does not exist and asserts `Err`.
