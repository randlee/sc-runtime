# Requirement: Repository layout: `examples/spike` stays outside the workspace

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0376: Repository layout: `examples/spike` stays outside the workspace

**Status:** Active  

### Requirement Statement

**MUST statements:**

- While `examples/spike` exists, the `exclude` list of the root `Cargo.toml` MUST name `examples/spike`.

### Rationale

This record holds the spike rule split out of [REQ-RUN-0001](../REQ-RUN-0001/requirements.md). `examples/spike` is a standalone package while it exists: it is not a workspace member and not a Cargo example. Its deletion is owned by [REQ-RUN-0103](../../requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] When `examples/spike` exists, the `[workspace] exclude` array of the root `Cargo.toml` contains `examples/spike`.

### Related Documents

- [REQ-RUN-0001](../REQ-RUN-0001/requirements.md) - the workspace and its members.

---
