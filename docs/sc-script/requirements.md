## REQ-SCR-0001: Script endpoints register through a typed shim for both script kinds

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Each script endpoint MUST be declared by one registration call.
- The registration call MUST register the script endpoint through `sc_command::Ops::add`.
- The registration call MUST accept a script of either script kind.

### Rationale

A consumer serves an endpoint implemented in a script (ANC-001: "one of the goals of sc-runtime it rapid development of python-rust apps."). Both kinds are supported (ANC-002: "python and monty"; ANC-020: "Keep Monty-Python parity in anchors"). Phase-l registers endpoints with a typed Rust shim, one line per endpoint; a config-only declaration is a later phase (ANC-003: "Typed shim, then config (Recommended)"). Registering through `sc_command::Ops::add` puts the endpoint on CLI, HTTP and MCP with a schema derived from the Rust request and response types, as for any other command.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers a Monty script endpoint and a Python script endpoint, one registration call each, and calls each over CLI, HTTP and MCP.
- [ ] The MCP tool schema of a registered script endpoint matches the schema of its Rust request type.

## REQ-SCR-0002: Scripts reach named stores with typed CRUD and custom queries in one pipeline

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST select a store by its configured store name.
- The host API MUST provide typed CRUD calls on the selected store.
- The host API MUST run a custom query through the same storage pipeline as typed CRUD calls.
- A custom query MUST run in the same transaction as the typed CRUD calls of the same script call.

### Rationale

The basic script endpoint does CRUD on one or more databases (ANC-004: "the most basic would do crud operations w/ one or more databases."). A script picks a database by name (ANC-012: "multiple databases: a script picks a store by its configured name"). Custom queries share the storage pipeline (ANC-011: "we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping"). One host API serves both script kinds (ANC-020: "Keep Monty-Python parity in anchors").

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty test and a Python test each insert, read, update and delete a row through the host API on a store chosen by name, in a project with two configured stores.
- [ ] A test runs a typed insert and a named custom query in one script call, fails the call, and observes that neither change is committed.

## REQ-SCR-0003: Each script endpoint has a config access level; secrets are opt-in

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST reject a config read by a script endpoint whose config access level is `none`.
- The host API MUST reject a config write by a script endpoint whose config access level is not `read-write`.
- The host API MUST write each accepted config write to the writable sc-config layer.

**MUST NOT statements:**

- The host API MUST NOT return a secret config value to a script endpoint that has not opted in to secrets.

### Rationale

A script endpoint may need config values (ANC-004: "the endpoint may also need access to config variables."), with read-only or read-write access chosen per endpoint (ANC-013: "should have option of read-only or read-write access"). The level `none` is the default so an endpoint gets only the access it declares; secrets need a separate opt-in for the same reason. The rules hold for both script kinds (ANC-020).

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test calls config get and set from endpoints with levels `none`, `read` and `read-write` and observes the rejections the statements require.
- [ ] A test observes an accepted write in the writable sc-config layer file.
- [ ] A test reads a secret key from an endpoint without the secrets opt-in and observes no value returned.

## REQ-SCR-0004: Script calls get injected logging with request id and trace context

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST give each script call a logger that writes to the sc-observability canonical log.
- Each log record that a script call writes MUST carry the request id of that script call.
- The host API MUST carry the trace context of each script call.

### Rationale

Logging is injected by the daemon, and OpenTelemetry follows once sc-observability supports it (ANC-005: "we definantly want logging injected and otel when sc-observability is improved."). Carrying the trace context now lets OpenTelemetry propagate later without a host API change. Both script kinds get the same logging (ANC-020: "Keep Monty-Python parity in anchors").

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test calls a script endpoint that logs one line and finds that line in the canonical log with the call's request id.
- [ ] A test reads the trace context from the host API inside a script call and finds the caller's trace id.

## REQ-SCR-0005: Script endpoint calls are timed, capped, time-limited and cancellable

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST record the elapsed time of each script endpoint call, labelled with that script endpoint's name.
- sc-script MUST stop a script endpoint call that runs longer than its call timeout.
- sc-script MUST stop a script endpoint call when its caller cancels it.

**MUST NOT statements:**

- sc-script MUST NOT run more simultaneous calls of a script endpoint than that script endpoint's concurrency cap.

### Rationale

ANC-015 makes each endpoint's concurrent-call limit adjustable by the consumer; Rand: "as long as we can adjust the value this is fine". The phase-l intent applies timeout and cancel to script endpoints and keeps timing per endpoint so a slow endpoint can be found and ported.

### Success Criteria

**Acceptance Criteria:**

- [ ] After one call of a script endpoint, a timing record carrying that endpoint's name and the call's elapsed time exists.
- [ ] With a concurrency cap of 1, a second simultaneous call of the same script endpoint does not start running while the first runs.
- [ ] Changing the consumer's configured concurrency cap changes the number of simultaneous calls that run.
- [ ] A script that runs longer than its call timeout is stopped and the call returns an error.
- [ ] A call cancelled by its caller is stopped and its script does not run to completion.

## REQ-SCR-0006: Script endpoints hot-reload by content hash at call time

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- When `scripts.reload` is enabled and a script file's content hash differs from the loaded script's hash at the start of a call, sc-script MUST run that call with the current file content.
- In debug builds, `scripts.reload` MUST default to enabled.
- In release builds, `scripts.reload` MUST default to disabled.

**MUST NOT statements:**

- sc-script MUST NOT use a file watcher to detect script changes.

### Rationale

ANC-014 requires hot reload for script endpoints; Rand: "why no hot relead? Is that difficult? ... 8. yes". Checking the content hash at call time needs no watcher thread and no file events, and release builds skip the check unless the consumer enables it.

### Success Criteria

**Acceptance Criteria:**

- [ ] In a debug build, editing a script file and calling its endpoint again returns the edited script's result without a restart.
- [ ] In a release build with default configuration, the same edit does not change the result.
- [ ] With `scripts.reload` disabled, the same edit does not change the result.

## REQ-SCR-0007: Python script endpoints run in separate processes over a JSON-lines bridge

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST run each Python script endpoint call in the Python process mode configured for that endpoint.
- A Python worker process MUST handle at most one request at a time.
- sc-script MUST exchange every message with a Python process as JSON lines over that process's stdin and stdout.

**MUST NOT statements:**

- sc-script MUST NOT run Python code inside the sc-runtime daemon process.

### Rationale

ANC-008 decides that Python endpoints run per call or on a worker pool and never embedded; Rand: "option for both process per call, worker pool.  embedded in the daemon seems to be worst performance and most dangerous unless I am missing something." One request per worker means Python concurrency comes from processes, not threads. JSON lines over stdin and stdout carry the request, host calls and replies, log records, the result and errors.

### Success Criteria

**Acceptance Criteria:**

- [ ] An endpoint configured for process per call starts a new Python process for each call.
- [ ] An endpoint configured for a named worker pool runs its calls on that pool's worker processes, and the pool holds the configured number of workers.
- [ ] Two simultaneous calls on a pool of one worker run one after the other.
- [ ] Every line a Python process writes to stdout parses as one JSON object.
- [ ] No Python interpreter is loaded into the sc-runtime daemon process.

## REQ-SCR-0008: The consumer controls the Python environment, uv by default

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Without a Python interpreter override, sc-script MUST start Python processes through uv with the project `scripts/pyproject.toml` and `scripts/uv.lock`.
- With a Python interpreter override configured, sc-script MUST start Python processes with that override instead of uv.

### Rationale

ANC-009 puts the Python environment under the consumer's control with uv as the default; Rand: "environment should be under the consumers control w/ default fast (uv?)." Monty scripts need neither uv nor an interpreter (ANC-020 allowed difference).

### Success Criteria

**Acceptance Criteria:**

- [ ] With no override, a Python call starts a process through uv that uses `scripts/pyproject.toml` and `scripts/uv.lock`.
- [ ] With an interpreter override set, a Python call starts the configured interpreter or command and does not start uv.

## REQ-SCR-0009: Scaffolded sc_runtime Python helper with pytest fixtures and a fake host

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The scaffold MUST include the `sc_runtime` package.
- `sc_runtime` MUST expose one Python function for each `ScriptHost` operation.
- `sc_runtime` MUST provide a pytest fixture that supplies a fake host.
- For the same inputs, the fake host MUST return the same results as the in-memory host of `sc_script::testing`.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Phase-l delivers a scaffolded Python helper: "we can do both in mvp if it doesn't take a lot of additional work" (ANC-010). Python test aids match the Rust and Monty ones: "Keep Monty-Python parity in anchors" (ANC-020). A fake host that behaves like the Rust in-memory host lets the same tests describe the endpoint contract in both languages.

### Success Criteria

**Acceptance Criteria:**

- [ ] A newly generated project contains `sc_runtime` with no compiled extension module.
- [ ] Each `ScriptHost` operation has a matching function in `sc_runtime`.
- [ ] A pytest test that requests the fixture receives a fake host and runs a script endpoint without a running daemon.
- [ ] One shared case table gives the same results against the fake host and against the in-memory host of `sc_script::testing`.

## REQ-SCR-0010: sc_script::testing contract helper keeps endpoint tests unchanged after a port to Rust

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The sc-script crate MUST provide the module `sc_script::testing`.
- `sc_script::testing` MUST provide an in-memory host.
- A contract test written with `sc_script::testing` MUST run unchanged against a script endpoint and against a Rust endpoint registered under the same name.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Consumers port endpoints to Rust once they know what is slow: "what I expect the pattern to be is consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust." (ANC-007). Tests that run against either implementation show that the port kept the endpoint contract.

### Success Criteria

**Acceptance Criteria:**

- [ ] `sc_script::testing` exports an in-memory host that implements `ScriptHost`.
- [ ] A contract test passes against a Monty script endpoint and against a Python script endpoint.
- [ ] After that endpoint is replaced by a Rust endpoint with the same name, `Req` type and `Resp` type, the same contract test passes with no change to its source.

## REQ-SCR-0011: Each script endpoint has an access mode that the host enforces and the op metadata shows

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- A script endpoint whose registration call gives no access mode MUST have the access mode `read-only`.
- The host API MUST fail with a typed error every write call made during a script call of a `read-only` script endpoint.
- The op metadata of a script endpoint MUST show its access mode.

**MUST NOT statements:**

- A Python worker pool that serves a `read-only` script endpoint MUST NOT serve a `read-write` script endpoint.

### Rationale

Rand asked for read-only and read-write workers and calls (ANC-021: "can you set up the concept of 'read-only' workers/calls? I a thinking about setting up read-only and read-write sessions at the http/mcp layer and authentication.  I.e. as a general feature users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier."). The host, not the script, enforces the mode so a script cannot bypass it: a `read-only` call's stores open only read transactions, so a typed CRUD write and a custom query write both fail, and its config access is capped at read whatever its config access level. The rule is the same for Monty and Python (ANC-020). Separate worker pools keep a `read-only` worker from ever holding a writable store. Showing the mode in the op metadata lets a later HTTP or MCP session layer enforce reader and editor logins; authentication itself is a later phase (ANC-022: "Auth is later phase.").

### Success Criteria

**Acceptance Criteria:**

- [ ] A script endpoint registered without an access mode reports `read-only` in its op metadata on CLI, HTTP and MCP; one registered as `read-write` reports `read-write`.
- [ ] For each script kind, a `read-only` script endpoint's typed insert, custom write query and config set each fail with the typed error and leave the store and config unchanged, while its reads succeed.
- [ ] A `read-only` script endpoint with config access level `read-write` gets the typed error on config set.
- [ ] With one `read-only` and one `read-write` Python script endpoint, no worker process serves calls of both.
