# Requirement: No public function in `sc-runtime` panics

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RT-0004: No public function in `sc-runtime` panics

**Status:** Active  

### Requirement Statement

This record applies the repo-level rule of NFR-RUN-0009 to `sc-runtime` and
adds no strictness beyond it. There is no exception for a use that carries an
explanatory comment. Test code is exempt. A panic raised inside a project
closure is the project's; `sc-runtime` is not required to catch it. A panic
construct here is any use of `unwrap`, `expect`, `panic!`, `unreachable!`,
`todo!`, `unimplemented!` or panicking `[]` indexing that is reachable from a
public function.

**MUST statements:**

- Every fallible public function or method of `sc-runtime` MUST return `Result<_, RuntimeError>`.

**MUST NOT statements:**

- A public function or method of `sc-runtime` MUST NOT panic on caller input or on an environment state.
- Code in `crates/sc-runtime/src` outside `#[cfg(test)]` code MUST NOT contain a panic construct.

### Rationale

These crates run inside long-lived daemons and under CLIs driven by agents; a
panic there is an outage or a failure no caller can parse. The repo-level
decision ADR-RUN-0006 is that every library API returns `Result<T, E>` with
one typed error enum per crate, and `RuntimeError` is that type for
`sc-runtime` (REQ-RT-0007).

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rn "unwrap()\|\.expect(\|panic!\|unreachable!\|todo!\|unimplemented!" crates/sc-runtime/src` prints no line outside `#[cfg(test)]` code, or each remaining match is shown by review to be unreachable from a public function. Review of the same code finds no `[]` indexing of a slice or map that can panic on a path reachable from a public function.
- [ ] Four tests in `crates/sc-runtime`, each of which calls `run()` in a bad environment and asserts that the call returns an `Err(RuntimeError)` value and that the test thread did not panic: (a) the lock on the instance root is already held; (b) the stores closure returns an error; (c) the TCP port to bind is already in use; (d) the explicit instance root is a regular file, not a directory.
- [ ] Inspection of the public API: every fallible public function or method of `sc-runtime`, including the constructor of `testing::DaemonFixture`, returns `Result<_, RuntimeError>`, and no public signature names `anyhow::Error` or `Box<dyn Error>`.

### Dependencies

**Related:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md)
- [NFR-RT-0008](../NFR-RT-0008/requirements.md)

### Related Documents

The repo-level rule is owned by [NFR-RUN-0009](../../../requirements.md): in
each of the four library crates, code reachable from a public function MUST
NOT use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`,
`unimplemented!` or panicking `[]` indexing, and every fallible public
operation returns `Result<T, E>` with `E` the crate's own typed error enum.
The repo-level decision is [ADR-RUN-0006](../../../architecture.md).

Version 1.1.0 moves the Phase C raw-input clarification of
`mcp_request_body`, which was appended to this record, to
[NFR-RT-0008](../NFR-RT-0008/requirements.md).

---
