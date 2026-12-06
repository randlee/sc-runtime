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

- `sc-invoke` MUST define the object-safe `Invoker` trait with `kind`, `validate` and `invoke`.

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

- `Invokers::register` MUST return `DuplicateKind` when the kind is already registered and keep the first registration.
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

- `ProcessInvoker` MUST write `input` to the child's stdin as one JSON document and close stdin.
- On exit code 0, `invoke` MUST return each non-empty stdout line parsed as a JSON object, in order.
- A stdout line that is not a JSON object MUST return `BadOutput` with its 1-based line number.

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

- `ProcessInvoker` MUST start the child with only the variables in `env`.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT pass any variable from the daemon's environment that is absent from `env`.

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

- `ProcessInvoker` MUST start `argv[0]` with `argv[1..]` as arguments and `cwd` as working directory when given.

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

- A non-zero exit MUST return `Exited { code }` with stderr as the message.
- A signal MUST return `Exited { code: None }`.
- A hook panic or interpreter crash MUST return `Panicked` with its message.
- Every `message` MUST be at most 4,096 bytes and valid UTF-8.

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

- `PythonInvoker` MUST run `interpreter script args...` through `ProcessInvoker`'s code path.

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

- `sc-invoke`'s normal, build and dev dependencies MUST NOT include the packages `monty`, `monty-types` or `monty-invoke` under any feature.

### Rationale

Monty is added by the separate `monty-invoke` crate; callers that run only process or Python jobs do not build Monty.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-invoke --all-features -e normal,build,dev` lists none of them.
