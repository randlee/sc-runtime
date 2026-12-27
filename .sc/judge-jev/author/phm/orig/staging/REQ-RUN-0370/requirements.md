# Requirement: Template CI: services and tools given to each answers fixture

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0370: Template CI: services and tools given to each answers fixture

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The template CI workflow MUST give Node 22 to each answers fixture whose `ui` is not `none`.
- The template CI workflow MUST give Playwright to each answers fixture whose `ui` is not `none`, for its smoke test.
- The template CI workflow MUST give each answers fixture that runs the schema staleness check the Postgres or MySQL service container its database layout needs.
- From the release that adds the `store-postgres` crate, the template CI workflow MUST give a Postgres service container to each answers fixture whose generated project needs PostgreSQL.

### Rationale

A fixture's commands cannot pass without the runtime its generated project uses: the user interface needs Node and a browser driver, and the schema staleness check of REQ-RUN-0343 migrates a real engine. The Node, Playwright and schema-check rules were added by the phase-j amendment of 2026-12-19. The `store-postgres` rule places no obligation on v0.1: the only accepted `db` value in v0.1 is `sqlite`, so no v0.1 fixture needs the container.

### Success Criteria

**Acceptance Criteria:**

- [ ] The matrix entry of a fixture with `ui` other than `none` sets up Node 22 and installs Playwright before `just test`.
- [ ] The matrix entry of a fixture that runs the schema staleness check declares the Postgres or MySQL service its layout needs, and the check passes.
- [ ] After `store-postgres` is released, the matrix entry of a fixture whose project needs PostgreSQL declares a Postgres service.

### Related Documents

**Requirements:**

- REQ-RUN-0701
- REQ-RUN-0336
- REQ-RUN-0343
