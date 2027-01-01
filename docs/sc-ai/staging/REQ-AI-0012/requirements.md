# Requirement: Event delivery and message size are bounded

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0012: Event delivery and message size are bounded

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `EventSink` MUST fail with `AI.BACKPRESSURE` when it already holds its bound of undelivered events.
- `send` MUST reject a message whose text is longer than `MAX_TEXT_BYTES` bytes.
- When a tool's output is longer than `MAX_TEXT_BYTES` bytes, the `output` field of its `ToolFinished` event, from any adapter, MUST hold that output truncated so that it, with the trailing marker `\n[truncated]`, fits in `MAX_TEXT_BYTES` bytes.

### Rationale

D8 B-3: a slow consumer cannot grow memory without limit, and an oversized message is refused before it is stored or dispatched. Hex-arch-1 wave-3 triage F7 applies the same bound to tool output, so a large tool result cannot grow an event without limit.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test fills an `EventSink` to its bound and observes `AI.BACKPRESSURE` on the next event.
- [ ] A `send` with text one byte over `MAX_TEXT_BYTES` fails and stores nothing.
- [ ] A tool whose output exceeds `MAX_TEXT_BYTES` yields a `ToolFinished` event whose `output` is at most `MAX_TEXT_BYTES` bytes and ends in `\n[truncated]`.
