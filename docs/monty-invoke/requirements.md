# monty-invoke Requirements

**Status:** Proposed on 2026-12-06 for phase-h. Source: [the phase-h PRD](../plans/phase-h/sc-cron-split-prd.md) section 5. Decision: ADR-RUN-0025 in `docs/architecture.md`.

## REQ-MINV-0001: MontyInvoker runs Monty jobs through the Invoker trait

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `MontyInvoker` MUST implement `sc_invoke::Invoker` with kind `monty`, bind `input` as the script's `input`, and return the script's list of dicts as `Output`.
- A script error MUST return `Panicked` with the error text.
- A return value that is not a list of dicts MUST return `BadOutput`.

### Rationale

Monty jobs run through the same interface as process and Python jobs, with the same JSON input and output (phase-h PRD section 2, Hook input and Hook output).

### Success Criteria

**Acceptance Criteria:**

- [ ] `return [{"n": input["a"] + 1}]` with input `{a: 1}` returns `[{"n": 2}]`.

## REQ-MINV-0002: A script is compiled once per source

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `MontyInvoker` MUST compile a given source text at most once per process, keyed by its SHA-256, and reuse the compiled form for later calls.

### Rationale

Monty hooks are the fast path; recompiling on every call wastes it.

### Success Criteria

**Acceptance Criteria:**

- [ ] 100 calls with the same source perform 1 compile, counted by a test hook.

## REQ-MINV-0003: Scripts call only registered host functions

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- A script MUST be able to call a function registered with `with_host_fn` by name.
- A call to an unregistered name MUST fail the run with `InvalidSpec` naming the function.

### Rationale

Host functions the app registers give fast calls to other binaries and are denied by default (phase-h PRD section 2, Monty).

### Success Criteria

**Acceptance Criteria:**

- [ ] A registered `echo` returns its argument.
- [ ] Calling `rm` fails with `InvalidSpec`.

## REQ-MINV-0004: Monty jobs honour timeout and cancel

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `MontyInvoker` MUST stop the interpreter at its next checkpoint after the timeout or cancel and return `TimedOut` or `Cancelled`.

### Rationale

A Monty job stops on the same signals as a process job.

### Success Criteria

**Acceptance Criteria:**

- [ ] An infinite-loop script returns `Cancelled` after the test fires the token.

## REQ-MINV-0005: monty-invoke does not depend on sc-cron

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST NOT statements:**

- `monty-invoke`'s dependencies MUST NOT include `sc-cron` under any feature.

### Rationale

sc-cron and monty-invoke never depend on each other (phase-h PRD section 3).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p monty-invoke --all-features` lists no `sc-cron`.
