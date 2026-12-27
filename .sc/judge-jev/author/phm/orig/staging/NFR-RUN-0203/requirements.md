# Requirement: Phase B signal tests fail closed off a GitHub-hosted runner

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RUN-0203: Phase B signal tests fail closed off a GitHub-hosted runner

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The dedicated signal-test job MUST run the Phase B signal tests.
- A Phase B signal test MUST exit without spawning a process unless all three runner values are present.

**MUST NOT statements:**

- A workflow or `just` recipe other than the dedicated signal-test job MUST NOT set `SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST`.

### Rationale

A signal test starts the real daemon as a separate process, which may collide with the developer's daemon or outlive the test. Requiring the two values GitHub sets on its hosted runners, in addition to the dedicated marker, keeps a stray marker on a developer's machine from starting a daemon there.

### Success Criteria

**Acceptance Criteria:**

- [ ] The Phase B generated SIGINT/SIGTERM tests exit without starting a daemon unless `SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST=1`, `GITHUB_ACTIONS=true` and `RUNNER_ENVIRONMENT=github-hosted` are all present, including when only the marker is set.
- [ ] A dedicated `ubuntu-latest` GitHub-hosted job runs the Phase B generated SIGINT/SIGTERM tests and sets their dedicated marker.
- [ ] A search of the workflows and `Justfile`s finds `SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST` set only by that job.

### Dependencies

**Related:**

- [NFR-RUN-0201](../NFR-RUN-0201/requirements.md)
- [NFR-RUN-0010](../NFR-RUN-0010/requirements.md)

### Implementation Notes

- Phase B fixes selection and detection for the generated real-daemon SIGINT/SIGTERM tests. Setting only `SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST=1` on a developer's host is insufficient: absence or mismatch of any of the three values fails closed.
- Selection of other generated daemon-process tests remains open in [NFR-RUN-0201](../NFR-RUN-0201/requirements.md).
- Split from [NFR-RUN-0010](../NFR-RUN-0010/requirements.md).

---
