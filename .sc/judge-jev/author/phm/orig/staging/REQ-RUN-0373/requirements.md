# Requirement: Release `0.7.0`: npm package and crates published

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

---

## REQ-RUN-0373: Release `0.7.0`: npm package and crates published

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The npm package `sc-runtime-ui` MUST be published at version `0.7.0` through the `npm` channel.
- Every published crate of the [REQ-RUN-0001](../REQ-RUN-0001/requirements.md) member table (members with `publish = false` excluded), including `sc-runtime-desktop`, MUST be published to crates.io at version `0.7.0` in the same release as `sc-runtime-ui`.

**MUST NOT statements:**

- A prerelease version of `sc-runtime-ui` MUST NOT be published before `0.7.0`.
- An interim port MUST NOT be built before `0.7.0`.

### Rationale

This record carries the release `0.7.0` amendment made to [REQ-RUN-0702](../REQ-RUN-0702/requirements.md) in phase-j; REQ-RUN-0702 keeps the earlier release obligations. The owner decided that the npm package is published with `0.7.0` itself, so a consumer never depends on a prerelease or on a copy of the client code.

### Success Criteria

**Acceptance Criteria:**

- [ ] npm shows `sc-runtime-ui@0.7.0`, published by the `npm` channel workflow.
- [ ] crates.io shows every workspace crate, including `sc-runtime-desktop`, at `0.7.0`.
- [ ] npm lists no prerelease version of `sc-runtime-ui` before `0.7.0`.
- [ ] No interim port exists in a consumer before `0.7.0`.

### Related Documents

- [REQ-RUN-0374](../REQ-RUN-0374/requirements.md) - the tagged commit of release `0.7.0`.

---
