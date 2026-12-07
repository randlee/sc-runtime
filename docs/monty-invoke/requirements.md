# monty-invoke Requirements

**Status:** Proposed on 2026-12-06 for phase-h. Source: [the phase-h PRD](../plans/phase-h/sc-cron-split-prd.md) section 4. Decision: ADR-RUN-0025 in `docs/architecture.md`. monty-invoke is async only (ADR-RUN-0025).

## REQ-MINV-0001: MontyInvoker runs Monty jobs through the Invoker trait

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `MontyInvoker` MUST implement `sc_invoke::Invoker`.
- The kind of `MontyInvoker` MUST be `monty`.
- `MontyInvoker` MUST bind the invocation's `input` as the script's `input`.
- The result that `MontyInvoker` uses MUST be the value of the script’s final expression.
- For a result that is a list of dictionaries, `MontyInvoker` MUST return those elements as `Output` in list order.
- When the result is not a list, `MontyInvoker` MUST return `BadOutput { item: 0 }`.
- For a result list containing an element that is not a dictionary, `MontyInvoker` MUST return `BadOutput`.
- For a result element that is not a dictionary, the `BadOutput` error MUST carry that element’s 1-based position in `item`.
- When the JSON encoding of the result exceeds `sc_invoke::MAX_OUTPUT_BYTES`, `MontyInvoker` MUST return `BadOutput { item: 0 }`.
- If the script raises an exception, `MontyInvoker` MUST return `Panicked`.
- For a script exception, the `Panicked` message MUST be the exception text.
- If the Monty runtime panics during a call, `MontyInvoker` MUST return `Panicked`.
- For a Monty runtime panic during a call, the `Panicked` message MUST start with `runtime panic:`.

### Rationale

Monty jobs run through the same interface as process and Python jobs, with the same JSON input and output and the same output limit (phase-h PRD section 2, Hook input and Hook output). `Panicked` is Monty only; the message prefix separates a runtime panic from a script exception.

### Success Criteria

**Acceptance Criteria:**

- [ ] `[{"n": input["a"] + 1}]` with input `{a: 1}` returns `[{"n": 2}]`.
- [ ] A script whose final expression is `5` returns `BadOutput { item: 0 }`.
- [ ] A script whose final expression is `[{}, 3]` returns `BadOutput { item: 2 }`.
- [ ] `raise ValueError("x")` returns `Panicked` with a message containing `x`.

## REQ-MINV-0002: Each invoker compiles a source once and runs each call on a fresh heap

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each `MontyInvoker` MUST compile a given source text at most once.
- `MontyInvoker` MUST use the SHA-256 of the source text as the key for its compiled bytecode.
- When the same `MontyInvoker` receives source it already compiled, it MUST reuse the compiled bytecode.
- `MontyInvoker` MUST execute every call with a new heap.

**MUST NOT statements:**

- An instance of `MontyInvoker` MUST NOT share its compiled bytecode cache with another instance.

### Rationale

Monty hooks are the fast path; recompiling on every call wastes it. The cache belongs to the configured invoker, so its limits and host functions always match the code that runs. A fresh heap per call keeps calls independent and does not depend on upstream warm-call APIs.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test in the crate makes two calls with the same source on one invoker and observes one compile.
- [ ] A script that sets a global on its first call does not see it on the second call.

## REQ-MINV-0003: Scripts call only registered host functions, which receive the call context

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- A Monty script MUST be able to call a host function registered with `with_host_fn` by supplying its registered name and one JSON argument.
- `MontyInvoker` MUST pass the invocation environment in `HostCtx` to the host function.
- `MontyInvoker` MUST pass the invocation deadline in `HostCtx` to the host function.
- `MontyInvoker` MUST pass the invocation cancellation token in `HostCtx` to the host function.
- For a script call to a host function with no registered name, `MontyInvoker` MUST return `InvalidSpec` with the function name.

### Rationale

Host functions the app registers give fast calls to other binaries and are denied by default (phase-h PRD section 2, Monty). Host functions are synchronous: one that blocks or starts a process must honour `deadline` and `cancel` itself, because monty-invoke cannot preempt it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A registered `echo` returns its argument.
- [ ] A registered host function sees the invocation's `env` and a deadline equal to the call start plus the job's timeout.
- [ ] Calling `rm` fails with `InvalidSpec`.

## REQ-MINV-0004: Monty jobs honour timeout and cancel

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- For each call, `MontyInvoker` MUST set the time limit in Monty's `ResourceLimits` to the job's `timeout`.
- When that time limit is exceeded, `MontyInvoker` MUST return `TimedOut`.
- When the cancellation token fires, `MontyInvoker` MUST stop the job at the next host function call.
- When the run stops at the next host function call after `cancel` fires, `MontyInvoker` MUST return `Cancelled`.

### Rationale

A Monty job stops on the same signals as a process job. Monty cannot interrupt pure computation from outside, so the time limit bounds it and cancel takes effect at the next host call.

### Success Criteria

**Acceptance Criteria:**

- [ ] An infinite-loop script with a 1 ms timeout returns `TimedOut`.
- [ ] A script that calls a host function in a loop, where the host function fires the token, returns `Cancelled`.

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
