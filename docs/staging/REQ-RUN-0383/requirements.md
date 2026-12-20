# Requirement: `just lint` enforces the boundary manifests

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0383: `just lint` enforces the boundary manifests

**Status:** Active  

### Requirement Statement

Split from [REQ-RUN-0005](../../requirements.md) on 2026-12-19 (phase-j, run-phase-j.56).

**MUST statements:**

- The `just lint` recipe in the root `Justfile` MUST run `sc-lint lint sc-boundary` against the boundary manifests of [REQ-RUN-0381](../REQ-RUN-0381/requirements.md).
- `just lint` MUST fail when a manifest is violated.

### Rationale

No dependency edge among `sc-config`, `sc-transport` and `sc-command` is one of the properties most likely to erode without anyone noticing; one convenient `use` breaks it, so it is checked mechanically by `sc-lint-boundary` on every lint run and not left to review.

### Success Criteria

**Acceptance Criteria:**

- [ ] `just lint` invokes `sc-lint-boundary` (inspect the recipe) and exits 0 on the default branch.
- [ ] Negative check: adding `sc-transport` as a dependency of `sc-command` in a scratch branch makes `just lint` exit non-zero with a boundary violation naming that edge.

### Dependencies

**Related:**

- REQ-RUN-0005
- REQ-RUN-0381
