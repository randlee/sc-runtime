# Requirement: Profile launch settings reach the child as configured

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0010: Profile launch settings reach the child as configured

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST launch a profile's child process with the backend's defaults for every launch setting the profile leaves unset.
- `sc-ai` MUST pass a profile's configured arguments to the child process at their configured positions.

### Rationale

AI-13, ANC-013 and ANC-017: a profile may add arguments and environment variables, and none is required.

### Success Criteria

**Acceptance Criteria:**

- [ ] With a fake child, a profile with only a backend launches with the backend's default command line and environment.
- [ ] With a fake child, configured arguments arrive at their exact positions.
