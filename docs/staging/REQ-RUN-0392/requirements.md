# Requirement: Template CI: script tools given to each answers fixture

**Status:** Active  
**Version:** 0.3.0  
**Created:** 2026-12-23  
**Last Updated:** 2026-12-24  
**Owner:** pyr  

---

## REQ-RUN-0392: Template CI: script tools given to each answers fixture

**Status:** Active  

### Requirement Statement

Split from the phase-l amendment of [REQ-RUN-0370](../REQ-RUN-0370/requirements.md)
on 2026-12-23 (architect ruling pyr 2), which keeps its four statements.

**MUST statements:**

- The template CI workflow MUST give free-threaded CPython 3.14t to each answers fixture whose `script_endpoints` is `true`.
- The template CI workflow MUST give pyright to each answers fixture whose `script_endpoints` is `true`.

### Rationale

A generated project with `script_endpoints` `true` links free-threaded CPython to run its Python script endpoints and their tests, and its `just lint` runs `pyright --strict` on `scripts/` (ADR-RUN-0034, REQ-SCR-0008, REQ-SCR-0009), and one with `python_wheel` `true` builds its wheel crate with maturin (REQ-RUN-0386, ANC-010), so their commands cannot pass without these tools. Giving a tool is only installing it: builds and tests still run only through the `just` recipes ([REQ-RUN-0390](../../requirements.md)). Amended 2026-12-24 (architect ruling, pyr 2026-12-24, on the owner's embedded-Python rulings): embedded CPython needs no uv, so CI gives CPython 3.14t and pyright instead; the maturin statement serves the `python_wheel` option, which is deferred with REQ-RUN-0386. Deferred 2026-12-24 (not in phase l; architect ruling pyr, plan gate run-phase-l.48): `python_wheel`, `<project>-pyext` and maturin are deferred with REQ-RUN-0386 and sprint wh. The maturin statement and its acceptance criterion are removed until then.

### Success Criteria

**Acceptance Criteria:**

- [ ] The matrix entry of a fixture with `script_endpoints` `true` installs free-threaded CPython 3.14t and pyright before `just lint` and `just test`.

### Related Documents

**Requirements:**

- REQ-RUN-0370
- REQ-RUN-0386
- REQ-RUN-0390
- REQ-RUN-0701
