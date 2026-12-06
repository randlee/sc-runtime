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

- `MontyInvoker` MUST implement `sc_invoke::Invoker`.
- The kind of `MontyInvoker` MUST be `monty`.
- `MontyInvoker` MUST bind the invocation's `input` as the script's `input`.
- `MontyInvoker` MUST return the script's list of dictionaries as `Output`.
- If the script reports an error, `MontyInvoker` MUST return `Panicked` carrying the script error text.
- When the script returns a value other than a list of dictionaries, `MontyInvoker` MUST return `BadOutput`.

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

- `MontyInvoker` MUST compile a given source text at most once per process.
- `MontyInvoker` MUST key the compiled form by the SHA-256 of its source text.
- For later calls with the same source text, `MontyInvoker` MUST reuse the compiled form.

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
- When a script calls a function whose name has no registration, the invocation MUST fail with `InvalidSpec` naming that function.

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

- When the timeout elapses or cancellation is requested, `MontyInvoker` MUST stop the interpreter at its next checkpoint.
- When stopped for timeout, `MontyInvoker` MUST return `TimedOut`.
- When stopped for cancellation, `MontyInvoker` MUST return `Cancelled`.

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

- The `monty-invoke` crate MUST NOT depend on the `sc-cron` crate under any Cargo feature.

### Rationale

sc-cron and monty-invoke never depend on each other (phase-h PRD section 3).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p monty-invoke --all-features` lists no `sc-cron`.
