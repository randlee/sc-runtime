# sc-invoke Requirements

**Status:** Proposed on 2026-12-06 for phase-h. Source: [the phase-h PRD](../plans/phase-h/sc-cron-split-prd.md) section 5. Decision: ADR-RUN-0025 in `docs/architecture.md`.

## REQ-INV-0001: One Invoker trait runs every job kind

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `sc-invoke` MUST allow callers to use the `Invoker` trait through a dynamic trait object.
- `Invoker` MUST provide `kind`.
- `Invoker` MUST provide `validate`.
- `Invoker` MUST provide `invoke`.

### Rationale

Cron, task hooks and other callers run jobs through one interface.

### Success Criteria

**Acceptance Criteria:**

- [ ] An external test crate holds a `ProcessInvoker` and a test invoker in one `Invokers` and calls each through `&dyn Invoker`.

## REQ-INV-0002: The registry holds one invoker per kind

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When a kind is already registered, `Invokers::register` MUST return `DuplicateKind`.
- When a kind is already registered, `Invokers::register` MUST keep the first registration.
- `Invokers::get` MUST return `None` for an unregistered kind.

### Rationale

A caller looks up the one invoker for a job's kind; a second registration for the same kind must not silently replace the first.

### Success Criteria

**Acceptance Criteria:**

- [ ] A second `process` registration fails and `get` still returns the first.
- [ ] `get("missing")` is `None`.

## REQ-INV-0003: A hook receives one JSON input and returns JSON lines

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `ProcessInvoker` MUST write `input` to the child's standard input as one JSON document.
- After writing that document, `ProcessInvoker` MUST close the child's standard input.
- On exit code 0, `invoke` MUST return the JSON objects parsed from the non-empty standard output lines in their original order.
- When an output line that must be parsed is not a JSON object, `invoke` MUST return `BadOutput` with its 1-based line number.

### Rationale

The caller acts on the lines directly; hooks never call a CLI or HTTP.

### Success Criteria

**Acceptance Criteria:**

- [ ] A script echoing two objects returns both.
- [ ] A line `oops` returns `BadOutput { line: 1 }`.

## REQ-INV-0004: The child's environment is exactly the env passed in

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `ProcessInvoker` MUST give the child exactly the environment variables specified in `env`.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT give the child an inherited variable absent from `env`.

### Rationale

The child gets only the map the application builds, never the daemon's environment (phase-h PRD section 2, Environment).

### Success Criteria

**Acceptance Criteria:**

- [ ] With daemon variable `SECRET=x` set and `env = {A: "1"}`, a child running `env` prints only `A=1`.

## REQ-INV-0005: A process job runs its argv without a shell

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `ProcessInvoker` MUST start the executable at `argv[0]`.
- `ProcessInvoker` MUST pass `argv[1..]` as the arguments to that executable.
- When `cwd` is given, `ProcessInvoker` MUST use it as the working directory.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT run the command through a shell.

### Rationale

Arguments reach the child as given, with no shell expansion.

### Success Criteria

**Acceptance Criteria:**

- [ ] The argument `$(echo hi)` reaches the child as that literal string.

## REQ-INV-0006: A failed run is an error with an id and a message

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the child exits with a non-zero code, `invoke` MUST return `Exited { code }`.
- When the child exits with a non-zero code, the error message MUST contain the standard error text, subject to the message byte limit.
- When a signal terminates the child, `invoke` MUST return `Exited { code: None }`.
- When a hook panics or its interpreter crashes, `invoke` MUST return `Panicked` with the panic or crash message.
- Each error message MUST be at most 4,096 bytes.
- Each error message MUST be valid UTF-8.

### Rationale

A hook panic or crash is a normal failed run with an error id and message (phase-h PRD section 2, Panics and crashes).

### Success Criteria

**Acceptance Criteria:**

- [ ] `exit 3` with stderr `bad` returns `Exited { code: Some(3) }` and `bad`.
- [ ] 10,000 bytes of stderr returns a 4,096-byte message.

## REQ-INV-0007: Timeout and cancel stop the whole process tree

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When `timeout` elapses, `invoke` MUST kill the job's process group (Unix) or job object (Windows), reap the child and return `TimedOut`.
- When `cancel` fires, `invoke` MUST kill the job's process group (Unix) or job object (Windows), reap the child and return `Cancelled`.
- If the `invoke` future is dropped, the child's process group MUST still be killed.

### Rationale

A stopped job leaves no process behind, including processes its child started.

### Success Criteria

**Acceptance Criteria:**

- [ ] A helper that spawns a grandchild and then blocks on a pipe the test controls leaves no process after a cancel; driven by the test, not by elapsed time.

## REQ-INV-0008: Python runs through the process path

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `PythonInvoker` MUST launch the configured interpreter with the script followed by its arguments.
- `PythonInvoker` MUST launch that command through `ProcessInvoker`'s execution path.

### Rationale

Python jobs share the process job's run, failure and environment handling instead of carrying their own.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python job that exits 2 returns `Exited { code: Some(2) }`.

## REQ-INV-0009: sc-invoke does not link Monty

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST NOT statements:**

- The `sc-invoke` package MUST NOT depend on the `monty` package as a normal dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty` package as a build dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty` package as a dev dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-types` package as a normal dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-types` package as a build dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-types` package as a dev dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-invoke` package as a normal dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-invoke` package as a build dependency under any feature.
- The `sc-invoke` package MUST NOT depend on the `monty-invoke` package as a dev dependency under any feature.

### Rationale

Monty is added by the separate `monty-invoke` crate; callers that run only process or Python jobs do not build Monty.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-invoke --all-features -e normal,build,dev` lists none of them.
