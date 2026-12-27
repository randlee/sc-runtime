# Requirement: Test fixture `DaemonFixture` in the `testing` module

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0006: Test fixture `DaemonFixture` in the `testing` module

**Status:** Active  

### Requirement Statement

**MUST statements:**

- sc-runtime MUST provide the public type `sc_runtime::testing::DaemonFixture`.
- Starting a `DaemonFixture` MUST give its daemon a newly created temporary directory as an explicit instance root.
- A `DaemonFixture` MUST start its daemon through the `Daemon::builder()` path.

### Rationale

Every generated project tests its operations against a real daemon. Without an isolated fixture those tests would share one socket and one database and could not run in parallel, and could collide with a developer's real daemon; the repo-level rule that every test uses its own tempdir instance root and runs in parallel is [NFR-RUN-0005](../../../requirements.md). The template's worked example (`widget.create` and `widget.get`) ships with a test built on this fixture ([REQ-RUN-0302](../../../requirements.md)). It does not run the CLI binary; host-run tests never do ([REQ-RUN-0312](../../../requirements.md)). The fixture's other duties are split by concern: accessors in [REQ-RT-0028](../REQ-RT-0028/requirements.md), shutdown in [REQ-RT-0029](../REQ-RT-0029/requirements.md), isolation and parallelism in [REQ-RT-0030](../REQ-RT-0030/requirements.md).

### Success Criteria

A criterion that spawns a client child process on a developer's host spawns a test helper, never the generated CLI binary ([REQ-RUN-0312](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] Inspection of the public API of `crates/sc-runtime` with the `test-util` feature enabled finds `sc_runtime::testing::DaemonFixture`.
- [ ] A test starts a fixture and asserts that its instance root is a directory that did not exist before the start and that holds the daemon's `daemon.lock`.
- [ ] A test starts a fixture from a builder made by `Daemon::builder()` with a project route, calls that route through the fixture's client, and asserts the expected response.

### Dependencies

**Related:**

- [REQ-RT-0028](../REQ-RT-0028/requirements.md)
- [REQ-RT-0029](../REQ-RT-0029/requirements.md)
- [REQ-RT-0030](../REQ-RT-0030/requirements.md)
- [NFR-RT-0003](../NFR-RT-0003/requirements.md)

### Implementation Notes

The name `DaemonFixture` is illustrative until the contract sprint pins it. `testing::DaemonFixture` sits behind the non-default cargo feature `test-util` ([NFR-RT-0003](../NFR-RT-0003/requirements.md)). The temporary directory is `tempfile`, an optional dependency of that feature only. `DaemonFixture::start_with(builder, cleanup)` accepts a ready `DaemonBuilder` constructed through production `Daemon::builder`, including its stores, routes, logger and optional MCP service. The fixture replaces the builder's instance root with a fresh temporary directory.

Phase C fixture cleanup target amendment: the single `DaemonFixture::start_with(builder, cleanup)` accepts a ready builder plus a once-only asynchronous application cleanup closure and runs production `run_with_cleanup` through the same internal runner. A caller without application cleanup passes an empty asynchronous closure. On normal stop and startup errors, preserve primary runtime error, drop unused setup closures before cleanup, retain successful stores/logger/instance lock until cleanup finishes, release endpoint in existing order, and physically join the fixture thread on shutdown/drop. Tests coordinate blocked cleanup, lock contention, startup failure, parallel fixtures, endpoint closure and startup-timeout no-detachment. No new public shutdown trigger or alternate lifecycle is introduced. Implementation is c-3.

### Related Documents

Also related (records not yet importable): [REQ-TRN-0001](../../../sc-transport/requirements.md).