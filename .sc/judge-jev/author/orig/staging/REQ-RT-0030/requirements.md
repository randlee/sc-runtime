# Requirement: `DaemonFixture` isolation and parallelism

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0030: `DaemonFixture` isolation and parallelism

**Status:** Active  

### Requirement Statement

**MUST statements:**

- On macOS and Linux, any number of `DaemonFixture` values MUST be able to run at the same time in one test binary under the default parallel test runner without sharing an instance resource.

**MUST NOT statements:**

- A `DaemonFixture` MUST NOT use a fixed path, such as `/tmp/...` or a path under the user's home directory.

### Rationale

Tests that share a socket or database cannot run in parallel and could collide with a developer's real daemon; the repo-level rule is [NFR-RUN-0005](../../../requirements.md). Split from [REQ-RT-0006](../REQ-RT-0006/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test starts several fixtures concurrently in one test binary, each writes a distinct value through its own daemon and reads it back, and each asserts it sees only its own value.
- [ ] A test asserts two live fixtures report different instance-root paths and different endpoints, and a search of `crates/sc-runtime/src` finds no literal `/tmp` or home path.
- [ ] `cargo test -p sc-runtime` passes under the default parallel runner, and passes when two such runs execute at the same time.

### Dependencies

**Related:**

- [REQ-RT-0006](../REQ-RT-0006/requirements.md)

### Implementation Notes

On Windows the caller supplies a distinct endpoint for each fixture (`endpoint_flag`, `transport.endpoint`, or `transport.tcp_port` before `start_with`). The fixture does not choose one. The parallelism test runs two fixtures.

### Related Documents

Also related (records not yet importable): [NFR-RUN-0005](../../../requirements.md).