# Requirement: Session process input and output handles

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0012: Session process input and output handles

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-invoke MUST offer a `send_line` operation on a long-running session that writes one line to the child's stdin and remains usable for subsequent lines after spawn.
- sc-invoke MUST expose the stdout of a long-running session as a line stream.

### Rationale

- Long-running sessions exchange input and output after spawn rather than receiving input only at launch.

### Success Criteria

**Acceptance Criteria:**

- [ ] A controlled child waits for input; after spawn returns, the caller calls `send_line` to send two successive input lines, each gated by an explicit child acknowledgement, and observes both acknowledgements.
- [ ] A controlled child emits two newline-terminated stdout lines; the exposed stream yields the two lines in order. The test drives child progress with explicit input and acknowledgements, without sleeps or timing assumptions.
