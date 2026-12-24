# Requirement: Template CI: script tools given to each answers fixture

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-23  
**Last Updated:** 2026-12-23  
**Owner:** pyr  

---

## REQ-RUN-0392: Template CI: script tools given to each answers fixture

**Status:** Active  

### Requirement Statement

Split from the phase-l amendment of [REQ-RUN-0370](../REQ-RUN-0370/requirements.md)
on 2026-12-23 (architect ruling pyr 2), which keeps its four statements.

**MUST statements:**

- The template CI workflow MUST give uv to each answers fixture whose `script_endpoints` is `true`.
- The template CI workflow MUST give maturin to each answers fixture whose `python_wheel` is `true`.

### Rationale

A generated project with `script_endpoints` `true` runs its Python script endpoints and their tests in the uv environment (ADR-RUN-0034, ANC-009), and one with `python_wheel` `true` builds its wheel crate with maturin (REQ-RUN-0386, ANC-010), so their commands cannot pass without these tools. Giving a tool is only installing it: builds and tests still run only through the `just` recipes ([REQ-RUN-0390](../../requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] The matrix entry of a fixture with `script_endpoints` `true` installs uv before `just test`.
- [ ] The matrix entry of a fixture with `python_wheel` `true` installs maturin before `just test`.

### Related Documents

**Requirements:**

- REQ-RUN-0370
- REQ-RUN-0386
- REQ-RUN-0390
- REQ-RUN-0701
