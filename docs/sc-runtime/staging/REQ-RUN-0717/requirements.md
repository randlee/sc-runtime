# Requirement: A project generated without ai has no AI surface

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0717: A project generated without ai has no AI surface

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

- A generated project with the `ai` option false MUST NOT contain an AI route.
- A generated project with the `ai` option false MUST NOT contain an sc-ai operation.
- A generated project with the `ai` option false MUST NOT contain an AI configuration key.

### Rationale

AI-01, ANC-016 and D8 C-3: no AI operations, routes, OpenAPI paths or configuration keys when AI is not selected.

### Success Criteria

**Acceptance Criteria:**

- [ ] Template CI generates the fixture with `ai` false and finds no AI path in the OpenAPI document, no sc-ai operation in the operation list and no AI key in the generated configuration.
