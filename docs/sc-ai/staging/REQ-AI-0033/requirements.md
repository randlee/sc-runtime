# Requirement: Codex child generations and unsupported requests

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0033: Codex child generations and unsupported requests

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The Codex adapter MUST answer an unsupported native request with a JSON-RPC error.

**MUST NOT statements:**

- The Codex adapter MUST NOT answer a native request id issued by an earlier child process.
- The Codex adapter MUST NOT create an approval for an unsupported native request.

### Rationale

D11 and D12 (13): each new Codex child process is a new generation whose request ids are unrelated to the previous child's.

### Success Criteria

**Acceptance Criteria:**

- [ ] A protocol fixture restarts the fake app-server and observes no reply to the old child's pending request id.
- [ ] A fixture sending an unknown request type receives a JSON-RPC error and no approval is stored.
