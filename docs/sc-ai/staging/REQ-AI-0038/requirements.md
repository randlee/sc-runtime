# Requirement: sc-ai Claude Code backend adapter

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0038: sc-ai Claude Code backend adapter

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide a Claude Code backend adapter that runs the `claude` CLI with `-p` in stream-json input and output mode as a child process spawned through `sc-invoke` session mode.
- The Claude Code adapter MUST use only these `claude` CLI interfaces: stream-json messages, `--input-format stream-json`, `--output-format stream-json`, `--verbose`, `--include-partial-messages`, `--model`, `--session-id`, `--resume`, `--permission-prompt-tool` with the value `stdio` (ask mode) or `--permission-mode`, the `can_use_tool` `control_request` in Claude's output stream and its matching `control_response`, SIGINT, SIGTERM and `claude auth status`.

**MUST NOT statements:**

- The Claude Code adapter MUST NOT send to or parse from `claude` any control message (`control_request` or `control_response`) except the `can_use_tool` approval exchange in Claude's output stream.

### Rationale

ANC-001 and ANC-002 (Rand, 2027-01-01). Spawning through `sc-invoke` keeps REQ-AI-0017 (no process outside `sc-invoke`); the Codex adapter is the precedent. Restricting the adapter to documented CLI interfaces avoids depending on the undocumented control protocol. The single `can_use_tool` approval exchange is allowed because ask mode (`--permission-prompt-tool stdio`) carries approvals through it. Sign-in checks are in REQ-AI-0040; minimum CLI version and transcript-replay tests are in REQ-AI-0041.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test run of the Claude Code adapter shows the `claude` child process was spawned through `sc-invoke` session mode with `-p` and stream-json input and output format arguments.
- [ ] Inspection of the adapter's arguments, signals and messages sent to and read from `claude` finds only the interfaces listed above and no `control_request` or `control_response` message other than the `can_use_tool` exchange.
- [ ] Replaying a transcript that contains a `can_use_tool` `control_request` produces an approval, and the adapter's reply is the matching `control_response`; replaying a transcript that contains any other `control_request` produces no reply from the adapter.

### Related Documents

- Amendment 0.2.0 (2027-01-01): amended per ANC-002 v2 and decision D28 (Rand, 2027-01-01: "yes: allows the single can_use_tool approval exchange in Claude's output stream"). The adapter now exchanges the `can_use_tool` `control_request` and its `control_response` for approvals; every other control message stays forbidden.
- Amendment 0.3.0 (2027-01-01): amended per ANC-002 v3 and decision D29 (Rand, 2027-01-01: "yes (to: add --input-format stream-json, --output-format stream-json, --verbose, --include-partial-messages and --model by name)"). The closed interface list in MUST statement 2 now names these flags.
