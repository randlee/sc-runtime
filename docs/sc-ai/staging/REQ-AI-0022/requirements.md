# Requirement: Recovery marks unknown outcomes without redispatch

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0022: Recovery marks unknown outcomes without redispatch

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- On restart, `sc-ai` MUST mark each run left without a terminal state as having an unknown outcome.
- On restart, `sc-ai` MUST set each pending approval to `ApprovalState::Unknown` or the Expired state.

**MUST NOT statements:**

- `sc-ai` MUST NOT dispatch a stored message or decision again on its own after a restart or a child process failure.
- `sc-ai` MUST NOT resend an approval that was pending at restart.

### Rationale

AI-09 and ANC-009: the transcript is recovered and ambiguous work is identified explicitly, not repeated. D12 (5) and D11 B-3: ai-core owns recovery, including approvals pending at restart.

### Success Criteria

**Acceptance Criteria:**

- [ ] A controlled fixture terminates the Codex child and restarts the daemon; the transcript is intact, the interrupted run shows an unknown outcome and the fake backend receives no repeated message or decision.
