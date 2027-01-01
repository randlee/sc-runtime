# Requirement: Generated CLI follow failure error

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0726: Generated CLI follow failure error

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The generated CLI command `ai --follow` MUST fail with error code `CLI.FOLLOW_FAILED` of kind UNAVAILABLE when the SSE data it receives is malformed or writing to stdout fails.

### Rationale

hex-arch-1 wave-4 triage F9, added for fix .42: a follow session that cannot parse its event stream or cannot deliver output has no further work it can do, so it reports one stable, documented error code instead of an ad hoc failure. REQ-RUN-0723 owns the `ai` subcommands and the `--follow` option itself.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated project test feeds `ai --follow` malformed SSE data and observes error code `CLI.FOLLOW_FAILED` with kind UNAVAILABLE.
- [ ] A generated project test runs `ai --follow` with a failing stdout and observes error code `CLI.FOLLOW_FAILED` with kind UNAVAILABLE.
