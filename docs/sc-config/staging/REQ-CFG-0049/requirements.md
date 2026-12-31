# Requirement: Bound directory cache retention

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0049: Bound directory cache retention

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `DirectoryCache` MUST be cloneable over shared state, so one instance serves every source in a process.
- The directory cache MUST expire entries after a time-to-live whose default is 60 minutes.
- When its configurable entry limit is set to N, the directory cache MUST retain at most N entries.

### Rationale

- Directory-keyed retention allows a daemon serving many teams to bound cached state.
- sc-config holds no process-global state (D13.8); the generated template holds the one instance and passes clones to every source.

### Success Criteria

- A clone of a `DirectoryCache` observes an entry loaded through the original.
- With default settings, an injected controlled clock advancing to 60 minutes causes an entry to expire; no wall clock is used.
- With a configured entry limit, adding directories never leaves more entries than that limit.
