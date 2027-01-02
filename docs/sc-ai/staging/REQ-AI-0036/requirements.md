# Requirement: sc-ai backend harness permission mode

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0036: sc-ai backend harness permission mode

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- For each backend harness, sc-ai MUST apply the permission mode read from that harness's sc-config variable to every new session and every resumed session on that harness.
- When that harness's sc-config variable is unset, sc-ai MUST use ask mode for its sessions.
- Each backend harness MUST support auto-approve mode.

### Rationale

ANC-004 (Rand, 2027-01-01): a continuous run on a big job must be able to run auto-approve on Claude Code and Codex. Approval modes like the ones each CLI offers are allowed. Saving the mode as an sc-config variable means that once it is set for a harness, new and resumed sessions use it without setting it again. Starting in ask keeps the existing approval flow (`BackendEvent::ApprovalRequested`, then the `decide` operation) as the default. Other permission modes are not built here and not forbidden.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each backend harness, with its sc-config variable set to auto-approve, a new session and a resumed session each complete a tool call with no approval emitted.
- [ ] For each backend harness, with its sc-config variable unset, a tool call in a new session emits an approval and waits for the `decide` operation.
