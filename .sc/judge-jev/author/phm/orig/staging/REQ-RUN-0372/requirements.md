# Requirement: Template CI: tools the workflow does not use

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0372: Template CI: tools the workflow does not use

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- The template CI workflow MUST NOT install or invoke Wyvern.
- The template CI workflow MUST NOT use the `cargo-generate-action` GitHub Action as its matrix mechanism.

### Rationale

The driver `scripts/new_project.py`, run through `just new`, is what is tested. Split from REQ-RUN-0701 on 2026-12-19.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -ri "wyvern" .github/workflows/` prints nothing.
- [ ] The matrix job contains no `uses:` line naming `cargo-generate-action`.

### Related Documents

**Requirements:**

- REQ-RUN-0701
