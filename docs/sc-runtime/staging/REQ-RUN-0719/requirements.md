# Requirement: A project generated with ai serves the AI operations and panel

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0719: A project generated with ai serves the AI operations and panel

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A generated project with the `ai` option true MUST serve the sc-ai operations from its daemon.
- A generated project with the `ai` option true MUST serve the AI panel from its daemon.
- Template CI MUST record the tested Nuxt UI version with the generation evidence.
- When the generated daemon cannot encode an AI event for its event stream, it MUST yield the internal error `AI.STREAM_SERIALIZE` (`AI event could not be encoded`) in place of that event.

### Rationale

AI-01: generating with AI must yield a daemon that serves the chat operations and panel; the tested Nuxt UI version is recorded with the evidence.

### Success Criteria

**Acceptance Criteria:**

- [ ] Template CI generates the web and SQLite fixture with `ai` true, starts its daemon and finds the sc-ai operations in the OpenAPI document and the AI panel served.
