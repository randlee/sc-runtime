## REQ-RT-0005: Signals that start graceful shutdown

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- While `run` is serving, `run` MUST start the shutdown sequence when the process receives SIGINT or SIGTERM.
- On Windows, while `run` is serving, `run` MUST start the shutdown sequence when the process receives Ctrl-C or Ctrl-Break.
- When the process receives one of these signals after `run` starts and before serving begins, `run` MUST start the shutdown sequence as soon as serving begins.

**MUST NOT statements:**

- `run` MUST NOT start the shutdown sequence on any event other than these signals and cancellation of the token passed to `DaemonBuilder::shutdown_on` ([REQ-RT-0009](../REQ-RT-0009/requirements.md)).

### Rationale

Daemons are restarted by people, by service managers and by tests, and each of them stops a daemon with a signal. Phase C amendment: Windows has no SIGTERM, so Ctrl-C and Ctrl-Break start the same sequence. `run` registers and polls both signal listeners before it takes the instance lock, opens the stores or binds, so a signal that arrives during startup is kept rather than lost. Startup has no abort and no deadline: the first signal during startup keeps the rule above and starts the shutdown sequence only once serving begins, so a startup stuck in instance-lock acquire, store open or bind is stopped by SIGKILL (owner decision, 2026-12-20). Cancelling the `shutdown_on` token, which `testing::DaemonFixture` uses to stop its own daemon ([REQ-RT-0006](../REQ-RT-0006/requirements.md)), is the only other trigger. Windows console close and service stop stay outside this signal contract. The sequence itself was split from this record: connection drain [REQ-RT-0023](../REQ-RT-0023/requirements.md), endpoint cleanup [REQ-RT-0024](../REQ-RT-0024/requirements.md), instance-lock release and return [REQ-RT-0025](../REQ-RT-0025/requirements.md), application cleanup [REQ-RT-0026](../REQ-RT-0026/requirements.md), drain bound and timeouts [REQ-RT-0027](../REQ-RT-0027/requirements.md).

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated machine, never on a developer's host ([NFR-RUN-0010](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] A `#[cfg(unix)]` test starts a daemon in a child process, sends SIGTERM to the child while it is serving, and asserts the child exits with the success code after the shutdown sequence.
- [ ] The same scenario with SIGINT passes the same assertions.
- [ ] A test sends a signal to the child before serving begins and asserts the child completes the shutdown sequence and exits with the success code once serving begins.
- [ ] Windows native isolated child tests send CTRL_C_EVENT and CTRL_BREAK_EVENT through real process-group console events and prove early registration, in-flight drain/cancel, cleanup, clean exit and restart. The existing in-process fixture trigger stays private; the tests never signal the test host.

### Dependencies

**Related:**

- [REQ-RT-0009](../REQ-RT-0009/requirements.md)
- [REQ-RT-0006](../REQ-RT-0006/requirements.md)
- [REQ-RT-0023](../REQ-RT-0023/requirements.md)
- [REQ-RT-0024](../REQ-RT-0024/requirements.md)
- [REQ-RT-0025](../REQ-RT-0025/requirements.md)
- [REQ-RT-0026](../REQ-RT-0026/requirements.md)
- [REQ-RT-0027](../REQ-RT-0027/requirements.md)

---
