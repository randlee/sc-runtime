# Requirement: sc-ai checks Claude Code sign-in before a run

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0040: sc-ai checks Claude Code sign-in before a run

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Before starting a Claude Code run, `sc-ai` MUST run `claude auth status`.
- When `claude auth status` reports not signed in, `sc-ai` MUST return a typed AI error without starting the Claude Code run.
- `sc-ai` MUST start a Claude Code run under either API-key authentication or login authentication.

### Rationale

ANC-005: a Claude Code run that starts without sign-in fails late and unclearly; checking first gives the caller a typed error it can act on, as `AI.CODEX_UNAUTHENTICATED` does for Codex. The Claude Code adapter itself is REQ-AI-0038.

### Success Criteria

**Acceptance Criteria:**

- [ ] With a fixture `claude` that records its invocations, starting a Claude Code run invokes `claude auth status` before the run command.
- [ ] With a fixture `claude auth status` that reports not signed in, starting a Claude Code run returns a typed AI error and the run command is never invoked.
- [ ] With a fixture `claude auth status` that reports API-key authentication, and again with one that reports login authentication, the Claude Code run starts.
