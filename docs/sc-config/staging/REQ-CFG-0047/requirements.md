# Requirement: Resolve one declared layer stack for a directory

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0047: Resolve one declared layer stack for a directory

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- For a caller-supplied directory, `sc-config` MUST resolve configuration using the declared `StandardLayers` slots, prefixes, aliases and custom sources for that directory.
- Directory resolution MUST expose the resolved file paths and every candidate file path, including absent files.

### Rationale

- One declared stack can serve different directories without the caller declaring its layers again.
- Exposing absent candidate paths lets the directory cache detect files created after resolution.

### Success Criteria

- Resolve two directories with different project configuration files from one declared stack; compare each result with that stack resolved for the corresponding directory.
- Verify that the exposed paths include resolved files and absent candidates for the declared slots.

### Dependencies

**Related:**

- [REQ-CFG-0032](../../requirements.md) governs process working-directory mutation.
