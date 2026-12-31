# Requirement: Named environment source registration

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0016: Named environment source registration

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-invoke` MUST expose a public `sc_invoke::EnvSource` trait with `name()` and a synchronous `source(&Path)` method returning `Result<Env, Error>`.
- `sc-invoke` MUST provide a public `EnvSources` named registry that accepts multiple built-in or custom environment sources of the same kind under distinct names.

### Rationale

The invocation layer is shared by cron, Monty and AI callers. Named registration lets an application select among several implementations of one source kind.

### Success Criteria

**Acceptance Criteria:**

- [ ] A consumer outside sc-invoke implements the public trait, names its source, and calls `source(&Path)` with its result bound to `Result<Env, Error>`.
- [ ] A deterministic registry test registers distinct names for two built-in sources of one kind and two consumer implementations of one kind, and resolves each name to its registered source.
