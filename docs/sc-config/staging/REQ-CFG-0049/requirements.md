# Requirement: Bound directory cache retention

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0049: Bound directory cache retention

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The directory cache MUST be a single cache shared throughout a process, keyed by directory.
- The directory cache MUST expire entries after a time-to-live whose default is 60 minutes.
- When its configurable entry limit is set to N, the directory cache MUST retain at most N entries.

### Rationale

- Directory-keyed retention allows a daemon serving many teams to bound cached state.

### Success Criteria

- Calls for the same directory in one process use the same cache.
- With default settings, a controlled clock advancing to 60 minutes causes an entry to expire.
- With a configured entry limit, adding directories never leaves more entries than that limit.
