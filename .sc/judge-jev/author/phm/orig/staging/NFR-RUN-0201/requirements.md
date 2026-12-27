# Requirement: Daemon-process tests run only on an isolated machine

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RUN-0201: Daemon-process tests run only on an isolated machine

**Status:** Active  

### Requirement Statement

**MUST statements:**

- A daemon-process test MUST execute only on an isolated machine.
- A test that is not safe on a developer's host MUST execute only on an isolated machine.
- A daemon-process test MUST exit without starting a daemon when it finds it is not on an isolated machine.
- The template's example test MUST place its database under its `DaemonFixture`'s `<instance-root>`.

### Rationale

On a developer's host the application's own daemon may be running, and a leaked test daemon would keep running after the test. A separate daemon process can outlive the test; a fixture under a temporary root cannot collide with the developer's daemon and cannot outlive the test process. An isolated machine lets the real daemon, the real singleton and the real service manager be exercised with nothing on the developer's machine at stake.

### Success Criteria

**Acceptance Criteria:**

- [ ] Every test, in this repository and in a generated project, that starts a daemon as a separate process (the child-process tests of [REQ-RT-0005](../../sc-runtime/staging/REQ-RT-0005/requirements.md), REQ-RT-0008 and REQ-RUN-0310, plus any future tests introduced with deferred REQ-RUN-0206) is a daemon-process test, and none of them executes on a developer's host, whichever command started the run.
- [ ] A daemon-process test run on a host that is not an isolated machine exits without starting a daemon.
- [ ] This repository's crate CI workflow runs this repository's daemon-process tests. Once the selection open question is decided, the fixture-matrix workflow also runs the generated-project daemon-process tests for every fixture.
- [ ] After the full test suite has run on a developer's host, no daemon process started by a test is still running. The same holds after a run in which a fixture was made to fail.
- [ ] Inspection of this repository's tests and of `template/` finds no test that spawns the generated `cli` binary other than daemon-process tests.
- [ ] Inspection of the template's example test finds its database path under the fixture's `<instance-root>`.

### Dependencies

**Related:**

- [NFR-RUN-0010](../NFR-RUN-0010/requirements.md)
- [NFR-RUN-0203](../NFR-RUN-0203/requirements.md)
- [REQ-RT-0005](../../sc-runtime/staging/REQ-RT-0005/requirements.md)
- [REQ-RT-0030](../../sc-runtime/staging/REQ-RT-0030/requirements.md)
- [REQ-RUN-0302](../../requirements.md)
- [REQ-RUN-0307](../../requirements.md)

### Implementation Notes

- The rule is about where a daemon-process test executes, not about which command starts it. Such tests exist in two places: this repository's crate tests, and tests of generated `cli` and `daemon` binaries that live in `template/` and are rendered into a project (REQ-RUN-0310 criterion 4).
- Decided in this document, as an interpretation of the owner's decision that the owner has not yet confirmed: a test that runs the daemon in-process through `DaemonFixture` on a fresh temporary `<instance-root>` MAY run on a developer's host, provided every resource the fixture daemon opens (the lock, the endpoint, the database files) is under that `<instance-root>`. Where the endpoint does not derive from `<instance-root>` (the Windows TCP default, [REQ-RT-0030](../../sc-runtime/staging/REQ-RT-0030/requirements.md)), fixture tests are daemon-process tests until that is decided. The example test's database rule is also [REQ-RUN-0302](../../requirements.md).
- Every test that executes the CLI binary is a daemon-process test, even though the Phase A CLI is report-only. Phase A proves CLI behaviour primarily through host-safe in-process paths and runs the minimal real-binary smoke on an isolated CI runner. This rule does not prescribe helper functions, attributes, or a generated unit-test layout.
- `<instance-root>`'s default location is undecided (REQ-TRN-0002).
- Building, provisioning or scripting a virtual machine is not part of v0.1 of this repository (decided by the owner). In v0.1 the isolated machine for this repository's own tests is the CI runner.
- Split from [NFR-RUN-0010](../NFR-RUN-0010/requirements.md). How the Phase B generated SIGINT/SIGTERM tests detect their runner is [NFR-RUN-0203](../NFR-RUN-0203/requirements.md).

Open question: beyond the Phase B generated SIGINT/SIGTERM scheme of [NFR-RUN-0203](../NFR-RUN-0203/requirements.md), how other daemon-process tests are selected and detect an isolated machine (a runner marker, cargo test filter, `#[ignore]`, or separate `just` recipe) is not decided. If that answer adds a `just` recipe, the closed recipe list of the generated `Justfile` ([REQ-RUN-0307](../../requirements.md)) is amended in the same change. The launchd comparison formerly described by deferred REQ-RUN-0206 is not a Phase A test; its future execution venue is decided with that optional layer.

### Related Documents

Also related (records not yet importable): [REQ-RUN-0310](../../requirements.md), [REQ-RUN-0206](../../requirements.md), [REQ-RT-0008](../../sc-runtime/requirements.md), [REQ-TRN-0002](../../sc-transport/requirements.md).

---
