# Requirement: Atomic configuration reads

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0050: Atomic configuration reads

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-config MUST expose a configuration file's complete old content or complete new content to the caller when that file changes during a caller-requested directory-cache rebuild.

### Rationale

A rebuild must not expose a mixture of file versions. Same-second change-detection races are accepted. Rereads are caller-requested; this requirement does not require a background watcher.

### Success Criteria

- With controlled old and new file contents and a controlled change during a requested rebuild, the caller receives exactly one complete version of the file, with no content mixed from the two versions.
