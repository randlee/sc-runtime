# Requirement: Monty merged environment access

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0020: Monty merged environment access

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-invoke MUST pass the merged environment map to every invoker, including MontyInvoker, as read-only for each selected environment-source option.

### Rationale

Every invoker needs the resolved environment regardless of which source option the job uses, without allowing changes to that map. REQ-MINV-0006 owns the Monty-side HostCtx handoff and deadline after environment resolution.

### Success Criteria

- For map, map+dotenv and map+config, each invoker, including MontyInvoker, receives the resolved entries in a read-only map.
