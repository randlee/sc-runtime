# sc-invoke Requirements

**Status:** Proposed on 2026-12-06 for phase-h. Source: [the phase-h PRD](../plans/phase-h/sc-cron-split-prd.md) section 4. Decision: ADR-RUN-0025 in `docs/architecture.md`. sc-invoke is async only (ADR-RUN-0025).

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

## REQ-INV-0003: A hook receives one JSON input and returns bounded JSON lines

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `ProcessInvoker` MUST write `input` to the child's standard input as one JSON document.
- After writing that document, `ProcessInvoker` MUST close the child's standard input.
- On exit code 0, `invoke` MUST return one JSON object for each non-empty standard output line.
- On exit code 0, `invoke` MUST return those JSON objects in the order of their lines.
- When an output line that must be parsed is not a JSON object, `invoke` MUST return `BadOutput`.
- In the `BadOutput` for a line that is not a JSON object, `item` MUST be the 1-based number of that line.
- `ProcessInvoker` MUST keep at most `MAX_OUTPUT_BYTES` (65,536 bytes) of standard output.
- `ProcessInvoker` MUST keep at most `MAX_OUTPUT_BYTES` of standard error.
- After a stream reaches `MAX_OUTPUT_BYTES`, `ProcessInvoker` MUST keep reading that stream until the child exits.
- `ProcessInvoker` MUST discard the bytes it reads from a stream past `MAX_OUTPUT_BYTES`.
- When standard output exceeds `MAX_OUTPUT_BYTES`, `invoke` MUST return `BadOutput`.
- In the `BadOutput` for standard output over `MAX_OUTPUT_BYTES`, `item` MUST be the 1-based number of the first line not kept in full.

### Rationale

The caller acts on the lines directly; hooks never call a CLI or HTTP. Capture is bounded so a hook cannot exhaust daemon memory, and draining continues so a child never blocks on a full pipe (phase-h PRD section 2, Hook output).

### Success Criteria

**Acceptance Criteria:**

- [ ] A script echoing two objects returns both.
- [ ] A line `oops` returns `BadOutput { item: 1 }`.
- [ ] A child that writes 1 MiB of standard output in one line and exits 0 returns `BadOutput { item: 1 }`, and the child has exited.

## REQ-INV-0004: The child's environment is the env passed in

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-31
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Before starting the child, `ProcessInvoker` MUST clear the environment inherited from the daemon by the child.
- `ProcessInvoker` MUST set every variable in the merged environment map in the child's environment.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT pass a daemon environment variable to the child if that variable is absent from the merged environment map.

### Rationale

The merged environment map is the complete map resolved under REQ-INV-0018. Named `env_passthrough` values are copied from the daemon into that map before spawn; they do not enable child environment inheritance. The child gets the resolved map, including those copied values, rather than inheriting the daemon environment (phase-n decisions D3, D4.3 and D9). Variables the operating system adds to every new process, such as `__CF_USER_TEXT_ENCODING` on macOS, come from the OS rather than the daemon and are outside this requirement.

### Success Criteria

**Acceptance Criteria:**

- [ ] With daemon variable `SECRET=x` set and a merged environment map of `{A: "1"}`, a child running `env` prints `A=1` and no `SECRET`.


- [ ] With daemon variables `COPIED=x` and `SECRET=y`, and `COPIED` named in `env_passthrough`, the child sees `COPIED=x` from the merged map and no `SECRET`.
## REQ-INV-0005: A process job runs its argv without a shell

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-07
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `ProcessInvoker` MUST start the executable at `argv[0]`.
- `ProcessInvoker` MUST pass `argv[1..]` as the arguments to that executable.
- When `cwd` is given, `ProcessInvoker` MUST use it as the working directory.
- When `argv[0]` is a relative path that contains a path separator, `validate` of `ProcessInvoker` MUST return `InvalidSpec`.
- When `argv[0]` is a bare program name, `ProcessInvoker` MUST search for it in the directories of the daemon's `PATH`.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT run `argv` through a shell.

### Rationale

Arguments reach the child as given, with no shell expansion.

Amended 2026-12-07: `argv[0]` is either an absolute path or a bare program name. Resolving a relative path such as `bin/hook` against the parent's or the job's `cwd` is platform-specific in `std::process`, so refusing it gives one behaviour on every platform. A bare program name is searched in the daemon's `PATH`, not in the job's environment, which `ProcessInvoker` clears; after `env_clear`, `std::process` alone searches only the platform default path.

### Success Criteria

**Acceptance Criteria:**

- [ ] The argument `$(echo hi)` reaches the child as that literal string.
- [ ] `validate` of argv `["bin/hook"]` returns `InvalidSpec`.
- [ ] A bare program name found only in a directory of the daemon's `PATH` runs with an empty job environment.
- [ ] A bare program name absent from every directory of the daemon's `PATH` returns `SpawnFailed`.

## REQ-INV-0006: A failed run returns an error of the right kind

**Status:** Proposed
**Version:** 0.5.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the child exits with a non-zero code, `invoke` MUST return `Exited { code }`.
- When a signal that the termination path did not send terminates the child, `invoke` MUST return `Killed`.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT return `Panicked`.

### Rationale

A failed run is a normal result with an error kind and message (phase-h PRD section 2, Panics and crashes). A crashing child process or Python interpreter cannot be told apart from a non-zero exit, so process failures are `Exited`; `Panicked` is reserved for Monty (REQ-MINV-0001). Amended 2026-12-27 (phase-m, D45): a child terminated by a signal is the `Killed` row of `InvokeError` (code `INVOKE.KILLED`, class `UNAVAILABLE`), and `Exited` always carries the exit code as a detail. Amended 2026-12-27 (phase-m, D48): this record keeps the error kind; the content of the error message moved to REQ-INV-0011. Amended 2026-12-27 (phase-m, D52): `Killed` applies only to a signal the termination path of REQ-INV-0007 did not send; after a timeout or cancel, `invoke` returns `TimedOut` or `Cancelled`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `exit 3` with stderr `bad` returns `Exited { code: 3 }`.
- [ ] A child that kills itself with SIGKILL returns `Killed`.

## REQ-INV-0007: Timeout and cancel stop the whole process tree

**Status:** Proposed
**Version:** 0.3.1
**Created:** 2026-12-06
**Last Updated:** 2027-01-01
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- On Unix, `ProcessInvoker` MUST start each child in a new process group.
- On Unix, the new process group MUST contain the child.
- On Unix, the new process group MUST contain every process the child starts.
- On Windows, `ProcessInvoker` MUST start each child in a new job object.
- On Windows, the new job object MUST contain the child.
- On Windows, the new job object MUST contain every process the child starts.
- Timeout and cancellation MUST use the same termination path.
- The termination path MUST kill the process group on Unix.
- The termination path MUST kill the job object on Windows.
- After the kill step, the termination path MUST wait no more than 5 seconds for the child to be reaped.
- When `timeout` elapses, `invoke` MUST run the termination path.
- After that termination path, `invoke` MUST return `TimedOut`.
- When `cancel` fires, `invoke` MUST run the termination path.
- After that termination path, `invoke` MUST return `Cancelled`.
- When killing the group or job object fails, the returned error message MUST say that the kill failed.
- If the child is not reaped within the 5-second wait, the returned error message MUST say that the child was not reaped within the wait.
- If the caller drops the `invoke` future before the child exits, the child's Unix process group or Windows job object MUST be killed.

### Rationale

A stopped job leaves no process behind, including processes its child started. After a dropped future the group is killed but reaping is left to the runtime; only a completed `invoke` proves the child was reaped.

Amended 2026-12-07 (owner ruling, option (a)): the grandchild's exit is shown by end of file on its inherited stdout and stderr; the child's absence is checked by its process id.

Amended 2027-01-01 (run-phase-o.1): the timeout criterion drives the timeout through a controlled input, because a 1 ms wall-clock timeout is timing-dependent and the project bans flaky tests.

### Success Criteria

**Acceptance Criteria:**

- [ ] A helper starts a grandchild that inherits the helper's stdout and stderr, prints both process ids and then blocks on a pipe the test holds; after the printed ids arrive the test fires `cancel`, `invoke` returns `Cancelled`, the grandchild's inherited stdout and stderr reach end of file, and the helper's process id no longer exists.
- [ ] The same helper is run with its timeout driven by a controlled input instead of wall-clock time: after the printed ids arrive, the test resolves the stop-reason future passed to `supervise` in `crates/sc-invoke/src/process.rs` with `StopReason::TimedOut` (or advances a paused Tokio clock past `timeout`); the result is `TimedOut`, the grandchild's inherited stdout and stderr reach end of file, and the helper's process id no longer exists.

## REQ-INV-0008: Python runs through the process path

**Status:** Proposed
**Version:** 0.1.1
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `PythonInvoker` MUST launch the configured interpreter with the script followed by its arguments.
- `PythonInvoker` MUST launch that command through `ProcessInvoker`'s execution path.

### Rationale

Python jobs share the process job's run, failure and environment handling instead of carrying their own.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python job that exits 2 returns `Exited { code: 2 }` (D45: `Exited` always carries the exit code).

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

## REQ-INV-0010: `InvokeError` is the error enum sc-invoke declares with `error_codes!`

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `InvokeError` MUST be the enum that the `sc_error::error_codes!` invocation of sc-invoke declares.

### Rationale

Each sc-runtime library crate declares its error codes once with `sc_error::error_codes!`, and that generated enum is its one error enum (phase-m ANC-002). Script failures become sc-error codes, and Monty errors are sc-invoke codes (decision D14, ANC-006). The error kinds the other sc-invoke records name, such as `Exited`, `BadOutput` and `Panicked`, are variants of this enum; the message of a failed run is the message of its `sc_error::Error`. That the crate defines no other error type is the error rule of NFR-RUN-0009, which this record does not restate.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection: `crates/sc-invoke/src` holds one `sc_error::error_codes!` invocation, and it declares `InvokeError`.
- [ ] A test converts `InvokeError::Exited` into `sc_error::Error` with `?` and asserts the code equals the `Exited` entry of the sc-invoke sc-error Catalog.

## REQ-INV-0011: The message of a failed run is bounded stderr text

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the child exits with a non-zero code, the error message MUST use the child's standard error text.
- Each error message MUST be at most 4,096 bytes.
- Each error message MUST be valid UTF-8.

### Rationale

A failed run is a normal result with an error kind and message (phase-h PRD section 2, Panics and crashes); the caller reads why the child failed from its standard error, and a bounded, valid UTF-8 message can be logged and serialized safely. Split from REQ-INV-0006 on 2026-12-27 (phase-m, D48): REQ-INV-0006 keeps the error kind and this record holds the message content.

### Success Criteria

**Acceptance Criteria:**

- [ ] `exit 3` with stderr `bad` returns the error message `bad`.
- [ ] 10,000 bytes of stderr returns a 4,096-byte message.
