# Requirement: The AI panel ships as a separate ./ai entry point

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0003: The AI panel ships as a separate ./ai entry point

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `@synaptic-canvas/runtime-ui` MUST export the AI panel from its `./ai` entry point.
- `@synaptic-canvas/runtime-ui` MUST declare Nuxt UI `>=4.7.0` as an optional peer dependency.

**MUST NOT statements:**

- The main entry point MUST NOT import Nuxt UI.

### Rationale

D1 and PRD section 7 (UI package): Nuxt UI is a dependency of the panel entry point alone, so apps generated without ai load none of it. D12 (1): as an optional peer dependency, Nuxt UI is installed only when the template adds it for `ai`, so REQ-RUN-0716 also holds.

### Success Criteria

**Acceptance Criteria:**

- [ ] The package's `exports` map has `./ai`, and the built main entry bundle contains no `@nuxt/ui` module.
