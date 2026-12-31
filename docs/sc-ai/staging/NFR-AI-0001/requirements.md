# Requirement: Streaming text does not slow the app's own writes

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-AI-0001: Streaming text does not slow the app's own writes

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- While text streams at the Ollama fixture rate, the p99 latency of the app's own writes MUST stay within 1.5 times its idle p99 on the same host.
- `sc-ai` MUST batch text deltas before queueing them for the existing writer.

### Rationale

AI-12 and D12 (22): the limit is set here, before the first run, so streaming cannot starve the shared writer.

### Success Criteria

**Acceptance Criteria:**

- [ ] A benchmark on one host measures the idle p99 and the streaming p99 of the app's own writes and finds the ratio at most 1.5.
- [ ] A store test observes fewer write transactions than text deltas for a streamed answer.
