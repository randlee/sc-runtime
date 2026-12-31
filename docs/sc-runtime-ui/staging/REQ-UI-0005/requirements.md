# Requirement: Opening the AI panel leaves other pages' styles unchanged

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-UI-0005: Opening the AI panel leaves other pages' styles unchanged

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- After the AI panel opens, every element of a non-panel page MUST have the same computed styles as before it opened.

### Rationale

D1: with preflight off, Nuxt UI still emits global base rules, theme variables and utilities, and the spike did not prove confinement, so confinement is an acceptance check of the panel work.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Playwright test records the computed styles of a non-panel page, opens the AI panel, returns and finds every recorded value unchanged.
