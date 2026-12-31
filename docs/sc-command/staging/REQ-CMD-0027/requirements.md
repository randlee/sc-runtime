# Requirement: Open doctor registration

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CMD-0027: Open doctor registration

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The doctor registry in `sc-command` MUST expose one public registration call for a consumer or subsystem to register its checks during daemon composition.

**MUST NOT statements:**

- Built-in doctor checks MUST NOT have a registration route other than that public registration call.

### Rationale

Consumers can extend daemon diagnostics through the same registration interface used by the subsystems.

### Success Criteria

- Register a consumer check and a subsystem check through the same public call while composing a daemon.
- Inspect all built-in check registrations and verify that each uses that call.
