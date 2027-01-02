# Requirement: Session stream capture bounds

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-INV-0013: Session stream capture bounds

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- For each long-running session, sc-invoke MUST limit each captured standard output line to the line limit the session caller sets when spawning the session, or to 65,536 bytes (`MAX_OUTPUT_BYTES`) when the caller sets none.
- For each long-running session, sc-invoke MUST capture at most 65,536 bytes (`MAX_OUTPUT_BYTES`) of standard error.

- When a standard output line of a long-running session exceeds that session's line limit, sc-invoke MUST end the read with a typed error.

**MUST NOT statements:**

- For each long-running session, sc-invoke MUST NOT apply the one-shot 64 KiB whole-stream cap to standard output.

### Rationale

Session output continues over the lifetime of the child. A per-line bound replaces the one-shot whole-stream cap, while standard error capture remains bounded. The caller sets the line limit because Claude Code stream-json and pi_agent_rust RPC lines that carry tool results exceed 64 KiB (REQ-AI-0038, REQ-AI-0039); 65,536 bytes (`MAX_OUTPUT_BYTES`) remains the default.

Amendment 0.2.0 (2027-01-01): per phase-o architect decision D4 (pyr), the session caller may set the standard output line limit when spawning a session; 65,536 bytes applies when none is set, and a longer line still ends the read with the same typed error.

### Success Criteria

**Acceptance Criteria:**

- [ ] Controlled byte sequences demonstrate a 65,536-byte maximum captured standard output line size when the caller sets no line limit.
- [ ] Controlled byte sequences demonstrate that a caller-set line limit replaces the 65,536-byte maximum captured standard output line size.
- [ ] A controlled sequence of lines below that maximum continues beyond 64 KiB of total standard output.
- [ ] A controlled standard error sequence exceeding 65,536 bytes leaves at most 65,536 captured bytes.
- [ ] A controlled standard output line exceeding 65,536 bytes ends the read with a typed error when the caller sets no line limit.
- [ ] A controlled standard output line exceeding a caller-set line limit ends the read with the same typed error.
