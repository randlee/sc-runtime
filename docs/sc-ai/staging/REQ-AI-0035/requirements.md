# Requirement: sc-ai EventSink flushes batched text within 100 ms

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0035: sc-ai EventSink flushes batched text within 100 ms

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai`'s `EventSink` MUST write its batched text to the event log no later than 100 ms after the first unwritten text arrives.
- `sc-ai`'s `EventSink` MUST write its batched text to the event log when the batched text reaches 4096 bytes.
- `sc-ai`'s `EventSink` MUST write its batched text to the event log before it writes a non-text event.

### Rationale

Anchor ANC-008 (phase o): the `EventSink` also saves batched text every 100 ms, not only at 4 KB, so short replies stream live. Today text is batched until 4096 bytes or a non-text event, so a reply shorter than 4 KB is not seen until the reply ends. The size and non-text flushes are kept alongside the new time flush.

### Success Criteria

**Acceptance Criteria:**

- [ ] With a paused Tokio clock, text under 4096 bytes sent to the `EventSink` is not in the event log 99 ms later and is in the event log once the clock has advanced 100 ms.
- [ ] With a paused Tokio clock, 4096 bytes of text sent to the `EventSink` are in the event log before the clock advances.
- [ ] Text followed by a non-text event appears in the event log before that non-text event.
