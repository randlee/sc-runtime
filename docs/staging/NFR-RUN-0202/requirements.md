# Requirement: Tests run on a developer's host exclude daemon-process work

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RUN-0202: Tests run on a developer's host exclude daemon-process work

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When `just test` has not run the daemon-process tests, its output MUST state that they were not run.

**MUST NOT statements:**

- A test that runs on a developer's host MUST NOT execute the CLI binary.
- When no isolated machine is available, `just test` MUST NOT execute daemon-process tests on the developer's host.

### Rationale

A fallback to the host would run a daemon-process test exactly where it can collide with the developer's daemon or leave a daemon running. Saying that the tests were not run keeps a green host run from being read as a run of them.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of this repository's tests and of `template/` finds no test that may run on a developer's host and spawns the generated `cli` binary.
- [ ] `just test` run on a developer's host with no isolated machine available starts no daemon process, and its output states that the daemon-process tests were not run.

### Dependencies

**Related:**

- [NFR-RUN-0201](../NFR-RUN-0201/requirements.md)
- [NFR-RUN-0010](../NFR-RUN-0010/requirements.md)

### Implementation Notes

- `just test` MAY run daemon-process tests by executing them inside an isolated machine, for example a virtual machine it can start.
- What `just test` covers is part of the standard SC `just` system, whose source of truth is the sc-lint project; this record constrains only where the tests execute.
- The CLI-binary rule is item 6 of the original NFR-RUN-0010; Phase A proves CLI behaviour primarily through host-safe in-process paths.
- Split from [NFR-RUN-0010](../NFR-RUN-0010/requirements.md); where daemon-process tests run is [NFR-RUN-0201](../NFR-RUN-0201/requirements.md).

Open question: the standard wording of what `just test` runs is not decided: only host-safe tests, or also the daemon-process tests by executing them inside an isolated machine when one can be started. It belongs to the standard SC `just` system (sc-lint) and applies to every repository, not only this one.

---
