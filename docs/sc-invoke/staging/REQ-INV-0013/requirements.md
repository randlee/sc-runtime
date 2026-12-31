# Requirement: Session stream capture bounds

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0013: Session stream capture bounds

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- For each long-running session, sc-invoke MUST limit each captured standard output line to 65,536 bytes (`MAX_OUTPUT_BYTES`).
- For each long-running session, sc-invoke MUST capture at most 65,536 bytes (`MAX_OUTPUT_BYTES`) of standard error.

- When a standard output line of a long-running session exceeds 65,536 bytes (`MAX_OUTPUT_BYTES`), sc-invoke MUST end the read with a typed error.

**MUST NOT statements:**

- For each long-running session, sc-invoke MUST NOT apply the one-shot 64 KiB whole-stream cap to standard output.

### Rationale

Session output continues over the lifetime of the child. A per-line bound replaces the one-shot whole-stream cap, while standard error capture remains bounded.

### Success Criteria

**Acceptance Criteria:**

- [ ] Controlled byte sequences demonstrate a 65,536-byte maximum captured standard output line size.
- [ ] A controlled sequence of lines below that maximum continues beyond 64 KiB of total standard output.
- [ ] A controlled standard error sequence exceeding 65,536 bytes leaves at most 65,536 captured bytes.
- [ ] A controlled standard output line exceeding 65,536 bytes ends the read with a typed error.
