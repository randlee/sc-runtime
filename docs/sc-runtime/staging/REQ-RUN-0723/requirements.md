# Requirement: The generated CLI has AI subcommands

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0723: The generated CLI has AI subcommands

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A generated CLI with the `ai` option true MUST include a subcommand for each sc-ai operation.
- The `--follow` option of the generated CLI MUST poll `events_after`.
- The AI request and response shapes used by the generated CLI MUST be plain structs and consts in the template's `api-types`.

**MUST NOT statements:**

- The generated CLI MUST NOT depend on `sc-ai`.

### Rationale

ANC-021 and D12 (20): CLI follow polls the paged replay operation; HTTP alone adds the SSE tail. D14(5) places the CLI's AI request and response shapes in the template's `api-types`, as for cron, without a dependency on `sc-ai`. D12(2) covers published crates; `api-types` is consumer code. NFR-RUN-0001 remains binding.

### Success Criteria

**Acceptance Criteria:**

- [ ] The generated CLI's help lists a subcommand per sc-ai operation.
- [ ] A generated project test runs the follow subcommand against a fixture session and observes `events_after` calls with an advancing cursor.
- [ ] The generated CLI's AI request and response shapes are plain structs and consts in the template's `api-types`.
- [ ] The generated CLI dependency graph contains no `sc-ai`.
