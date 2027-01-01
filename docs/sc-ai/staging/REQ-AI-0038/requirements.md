# Requirement: sc-ai Claude Code backend adapter

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0038: sc-ai Claude Code backend adapter

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide a Claude Code backend adapter that runs the `claude` CLI with `-p` in stream-json input and output mode as a child process spawned through `sc-invoke` session mode.
- The Claude Code adapter MUST use only these `claude` CLI interfaces: stream-json messages, `--session-id`, `--resume`, `--permission-prompt-tool` or `--permission-mode`, SIGINT, SIGTERM and `claude auth status`.

**MUST NOT statements:**

- The Claude Code adapter MUST NOT exchange `control_request` or `control_response` messages with `claude`, in either direction.

### Rationale

ANC-001 and ANC-002 (Rand, 2027-01-01). Spawning through `sc-invoke` keeps REQ-AI-0017 (no process outside `sc-invoke`); the Codex adapter is the precedent. Restricting the adapter to documented CLI interfaces avoids depending on the undocumented control protocol. Sign-in checks are in REQ-AI-0040; minimum CLI version and transcript-replay tests are in REQ-AI-0041.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test run of the Claude Code adapter shows the `claude` child process was spawned through `sc-invoke` session mode with `-p` and stream-json input and output format arguments.
- [ ] Inspection of the adapter's arguments, signals and messages sent to and read from `claude` finds only the interfaces listed above and no `control_request` or `control_response` message.
