# Requirement: No test variant of the daemon

**Status:** Active  
**Version:** 0.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RUN-0010: No test variant of the daemon

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- This repository and `template/` MUST NOT contain a test variant of the daemon.
- Production daemon code MUST NOT contain a test-only switch.
- A change made so that a test can run on a developer's host MUST NOT weaken the `daemon.lock` singleton.

### Rationale

Integration tests want to run the daemon. On a development machine the application's real daemon is usually running too, so a test daemon either collides with it or has to be made different from it. Both paths have been taken in another SC project, with a known result: thousands of daemons left running by tests, and a singleton gate that had to be strengthened to stop them. The tempting fix is a test daemon, an executable that is mostly the daemon but safe to run in tests. It drifts from the real daemon, it doubles the code to maintain, and the tests stop proving anything about production. A virtual machine removes the collision instead of working around it. Naming the virtual machine as the escape path keeps the next person from designing the test daemon.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of the workspace and `template/` finds no crate, binary target, cargo feature or `cfg` flag whose purpose is a test variant of the daemon. The `testing` module, its use of the public `DaemonBuilder::shutdown_on` ([REQ-RT-0009](../../sc-runtime/staging/REQ-RT-0009/requirements.md)) and a feature that only gates that module are not such a variant.
- [ ] Inspection finds no branch in `crates/sc-runtime/src` that changes the daemon's behaviour under test.
- [ ] Inspection finds no change to the acquisition of `daemon.lock` that skips or relaxes the lock for tests.

### Dependencies

**Related:**

- [REQ-RT-0006](../../sc-runtime/staging/REQ-RT-0006/requirements.md)
- [REQ-RT-0009](../../sc-runtime/staging/REQ-RT-0009/requirements.md)
- [REQ-RT-0029](../../sc-runtime/staging/REQ-RT-0029/requirements.md)
- [NFR-RT-0003](../../sc-runtime/staging/NFR-RT-0003/requirements.md)
- [NFR-RUN-0201](../NFR-RUN-0201/requirements.md)

### Implementation Notes

- Decided by the owner on 2026-09-20; not stated by the sc-runtime design. It applies to this repository and, through REQ-RUN-0311, to every generated project.
- Tests exercise the production daemon code: either in-process through `sc_runtime::testing::DaemonFixture`, which runs the same `Daemon::builder()` path ([REQ-RT-0006](../../sc-runtime/staging/REQ-RT-0006/requirements.md)), or by starting the real daemon binary.
- The `testing::DaemonFixture` module of `sc-runtime`, its stopping of the daemon through the public `DaemonBuilder::shutdown_on` ([REQ-RT-0009](../../sc-runtime/staging/REQ-RT-0009/requirements.md); the fixture's use of it is [REQ-RT-0029](../../sc-runtime/staging/REQ-RT-0029/requirements.md)) and the cargo feature `test-util` that only gates that module ([NFR-RT-0003](../../sc-runtime/staging/NFR-RT-0003/requirements.md)) are not a test variant of the daemon and not a test-only switch.
- When a test cannot be made safe on a developer's host, the answer is to run it on an isolated machine ([NFR-RUN-0201](../NFR-RUN-0201/requirements.md)), not a test-only daemon, a weaker singleton or a test-only switch. The `daemon.lock` singleton is REQ-RT-0002.
- This record was split by concern on 2026-12-19. Where daemon-process tests run is [NFR-RUN-0201](../NFR-RUN-0201/requirements.md); what `just test` does without an isolated machine is [NFR-RUN-0202](../NFR-RUN-0202/requirements.md); how the Phase B generated signal tests detect their runner is [NFR-RUN-0203](../NFR-RUN-0203/requirements.md).

The production tool-crate exclusion is enforced across the five release crates by the `production-tool-boundary` lint companion in `sc-lint.toml`: package identity checks cover normal/build, renamed and target-specific dependencies, production Rust imports, and Cargo normal/build transitive trees for supported production features. Dev-only fixtures remain permitted. The Monty registry and optional adapters are documented in [the generated example](../../sc-cron/monty-generated-example.md).

### Related Documents

Also related (records not yet importable): [REQ-RUN-0311](../../requirements.md), [REQ-RT-0002](../../sc-runtime/requirements.md).

---
