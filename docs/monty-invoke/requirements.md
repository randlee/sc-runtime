# monty-invoke Requirements

**Status:** Proposed on 2026-12-06 for phase-h. Source: [the phase-h PRD](../plans/phase-h/sc-cron-split-prd.md) section 4. Decision: ADR-RUN-0025 in `docs/architecture.md`. monty-invoke is async only (ADR-RUN-0025).

## REQ-MINV-0001: MontyInvoker runs Monty jobs through the Invoker trait

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-25
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-25 (phase-l, run-phase-l.waves-wave_3.3): the list-of-dictionaries result rules apply to `Invoker::invoke` only; `MontyInvoker::invoke_value` returns any JSON value (REQ-MINV-0007).

**MUST statements:**

- `MontyInvoker` MUST implement `sc_invoke::Invoker`.
- The kind of `MontyInvoker` MUST be `monty`.
- `MontyInvoker` MUST bind the invocation's `input` as the script's `input`.
- The result that `Invoker::invoke` uses MUST be the value of the script’s final expression.
- For a result that is a list of dictionaries, `Invoker::invoke` MUST return those elements as `Output` in list order.
- When the result is not a list, `Invoker::invoke` MUST return `BadOutput { item: 0 }`.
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
- [ ] Through `Invoker::invoke`, a script whose final expression is `5` returns `BadOutput { item: 0 }`.
- [ ] Through `Invoker::invoke`, a script whose final expression is `[{}, 3]` returns `BadOutput { item: 2 }`.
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

## REQ-MINV-0003: Scripts call only registered host functions, which the invoker awaits without blocking

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-24
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-23 (phase-l, architect ruling pyr 3; ADR-RUN-0034 decision 9, ruling R4): host functions are async, and the three `HostCtx` statements moved verbatim to REQ-MINV-0006.

**MUST statements:**

- A Monty script MUST be able to call an async host function registered with `with_async_host_fn` by supplying its registered name and one JSON argument.
- For a script call to a host function with no registered name, `MontyInvoker` MUST return `InvalidSpec` with the function name.
- At a `FunctionCall`, `MontyInvoker` MUST await the host function outside the blocking worker.

**MUST NOT statements:**

- `MontyInvoker` MUST NOT call `block_on` to run a host function.

### Rationale

Host functions the app registers give fast calls to other binaries and are denied by default (phase-h PRD section 2, Monty). Host functions are async (ADR-RUN-0034 decision 9, ruling R4): script endpoint host calls reach async storage code, and calling it with `block_on` would block a thread inside async code, which NFR-RUN-0002 and ADR-RUN-0011 forbid, so the invoker awaits the host function between Monty's start and resume steps instead, and resumes the script with its result. Amended 2026-12-24 (architect ruling pyr, plan gate run-phase-l.32): async host functions are registered with `with_async_host_fn`; sync host functions stay `with_host_fn`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A registered `echo` returns its argument.
- [ ] A registered async host function that awaits a `tokio::time::sleep` returns its value to the script.
- [ ] Calling `rm` fails with `InvalidSpec`.
- [ ] `grep -rn block_on` over the `monty-invoke` sources prints no line.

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

## REQ-MINV-0006: Host functions receive the call context

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-31
**Owner:** arch-ai

### Requirement Statement

Split from REQ-MINV-0003 on 2026-12-23 (phase-l, architect ruling pyr 3); the three `HostCtx` statements and their acceptance criterion moved verbatim. Amended 2026-12-25 (phase-l, run-phase-l.waves-wave_3.3): the deadline is a `tokio::time::Instant`.

**MUST statements:**

- `MontyInvoker` MUST pass the invocation's merged environment map read-only in `HostCtx` to the host function.
- `MontyInvoker` MUST pass the invocation deadline in `HostCtx` to the host function.
- The `HostCtx` deadline MUST be a `tokio::time::Instant` equal to `tokio::time::Instant::now()` at post-resolution call entry, after environment resolution, plus the job's `timeout`.
- `MontyInvoker` MUST pass the invocation cancellation token in `HostCtx` to the host function.

### Rationale

A host function that waits or starts a process must honour `deadline` and `cancel` itself, because monty-invoke cannot preempt it; it can only do so if it receives them (phase-h PRD section 2, Monty). The deadline is on the tokio clock and is fixed at post-resolution call entry, after environment resolution, so a host function can pass it to `tokio::time::timeout_at` and a test with a paused tokio clock observes it exactly.

### Success Criteria

**Acceptance Criteria:**

- [ ] A registered host function sees the invocation's merged `env` map read-only, the invocation cancellation token, and a deadline equal to post-resolution call entry plus the job's timeout.
- [ ] With a paused tokio clock and environment resolution held at a controlled barrier, advance the clock during resolution, then release it. A registered host function sees a `HostCtx` deadline exactly equal to the tokio `Instant` at post-resolution call entry plus the job's `timeout`.

## REQ-MINV-0007: MontyInvoker::invoke_value returns the final expression as any JSON value

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-25
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (phase-m, decisions D14 and D28): monty-invoke declares no error enum of its own, so `MontyInvoker::invoke_value` returns `sc_error::Error`, and its code is read with `InvokeError::of`, the sc-invoke enum (REQ-INV-0010).

**MUST statements:**

- `MontyInvoker::invoke_value` MUST return the value of the script’s final expression as a `serde_json::Value` of any JSON type.
- When the script’s final expression has no JSON representation, `MontyInvoker::invoke_value` MUST return an `sc_error::Error` whose `InvokeError::of` value is `BadOutput { item: 0 }`.
- When the JSON encoding of the final expression exceeds `sc_invoke::MAX_OUTPUT_BYTES`, `MontyInvoker::invoke_value` MUST return an `sc_error::Error` whose `InvokeError::of` value is `BadOutput { item: 0 }`.
- For a script that `Invoker::invoke` stops with an error before its final expression, `MontyInvoker::invoke_value` MUST return an `sc_error::Error` whose `InvokeError::of` value is the `InvokeError` that `Invoker::invoke` returns.

### Rationale

Some callers need a script's result as a scalar, object, list or null rather than as a list of `Output` items; `Invoker::invoke` keeps its list-of-dictionaries contract (REQ-MINV-0001), so the any-value result is a separate method. It runs under the same limits and output cap so a script cannot escape them by being called through it.

### Success Criteria

**Acceptance Criteria:**

- [ ] Final expressions `5`, `"s"`, `None`, `[1, 2]` and `{"a": 1}` return `5`, `"s"`, `null`, `[1, 2]` and `{"a": 1}`.
- [ ] A test asserts that `InvokeError::of` on the `sc_error::Error` returned for a final expression whose JSON encoding exceeds `sc_invoke::MAX_OUTPUT_BYTES` is `Some(InvokeError::BadOutput { item: 0 })`.
- [ ] A test runs an infinite-loop script with a 1 ms timeout through `invoke_value` and asserts that `InvokeError::of` on the returned `sc_error::Error` is `Some(InvokeError::TimedOut)`.

## REQ-MINV-0008: MontyInvoker failures are sc-invoke codes

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Every error that `MontyInvoker` returns MUST carry the code of an `InvokeError` variant.

### Rationale

Monty errors are sc-invoke codes (decision D14, ANC-006), so a Monty script exception, a runtime panic, a timeout and a cancellation reach the caller with the same codes as process and Python jobs. `InvokeError` is the enum sc-invoke declares with `sc_error::error_codes!` (REQ-INV-0010). Through `Invoker::invoke` the error is an `InvokeError` value; a function that returns `sc_error::Error` under the error rule of NFR-RUN-0009 carries the same code. Amended 2026-12-27 (phase-m, architect decision D74; owner no-flaky-tests rule): the 1 ms wall-clock timeout criterion is replaced by a paused-clock criterion. `invoke_value` takes no deadline parameter; the deadline is the start plus the job timeout on the tokio clock, so advancing the paused clock expires it deterministically.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test runs `raise ValueError("x")` and asserts the `sc_error::Error` made from the returned error has the code of `InvokeError::Panicked`.
- [ ] A test pauses the tokio clock, calls `MontyInvoker::invoke_value` on a script that awaits an asynchronous host function that never completes, advances the tokio clock past the job timeout, and asserts the returned error has the code of `InvokeError::TimedOut`; the test uses no sleep, no wall-clock wait and no load assumption.
