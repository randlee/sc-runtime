## REQ-SCR-0001: Script endpoints register through a typed shim for both script kinds

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Each script endpoint MUST be declared by one registration call.
- The registration call MUST register the script endpoint through `sc_command::Ops::add` with a `Surfaces` value.
- The registration call MUST accept a script of either script kind.
- The registration call MUST accept an access mode for the script endpoint.

### Rationale

A consumer serves an endpoint implemented in a script (ANC-001: "one of the goals of sc-runtime it rapid development of python-rust apps."). Both kinds are supported (ANC-002: "python and monty"; ANC-020: "Keep Monty-Python parity in anchors"). Phase-l registers endpoints with a typed Rust shim, one line per endpoint; a config-only declaration is a later phase (ANC-003: "Typed shim, then config (Recommended)"). Registering through `sc_command::Ops::add` puts the endpoint on CLI, HTTP and MCP with a schema derived from the Rust request and response types, as for any other command. The `Surfaces` value selects the HTTP and MCP surfaces exactly as it does for a Rust operation, and the access mode given at registration is published as op metadata (an MCP `readOnlyHint` annotation, an OpenAPI `x-access-mode` extension and CLI help) without a separate metadata registry (ADR-CMD-0002). Amended 2026-12-23 in phase-l (records pass 1, rulings R5, R6).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers a Monty script endpoint and a Python script endpoint, one registration call each, and calls each over CLI, HTTP and MCP.
- [ ] The MCP tool schema of a registered script endpoint matches the schema of its Rust request type.
- [ ] A script endpoint registered with a `Surfaces` value that disables MCP has an HTTP route and no MCP tool.
- [ ] A script endpoint registered with access mode `read-write` shows `read-write` in its MCP tool annotation, OpenAPI operation and CLI help.

## REQ-SCR-0002: Scripts reach named stores with typed CRUD and custom queries in one pipeline

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST select a store by its configured store name.
- The host API MUST provide typed CRUD calls on the selected store.
- The host API MUST run a custom query by its name through the same storage pipeline as typed CRUD calls.
- The host API MUST run all steps of one `transaction` call in one storage transaction.

### Rationale

The basic script endpoint does CRUD on one or more databases (ANC-004: "the most basic would do crud operations w/ one or more databases."). A script picks a database by name (ANC-012: "multiple databases: a script picks a store by its configured name"). Custom queries share the storage pipeline (ANC-011: "we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping"). One host API serves both script kinds (ANC-020: "Keep Monty-Python parity in anchors"). No storage transaction spans a script call, because a storage transaction may be rerun (REQ-STO-0104) and the SQLite store has a single writer (ADR-RUN-0012); a script makes one atomic `transaction` call instead, and reads, logging and config calls run outside it. The consumer writes each custom query in its engine's SQL inside the generated store crate, and sc-script only routes it by name, so there is no portable query layer (NFR-RUN-0204). Amended 2026-12-23 in phase-l (records pass 1, rulings R1, R2).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty test and a Python test each insert, read, update and delete a row through the host API on a store chosen by name, in a project with two configured stores.
- [ ] A test makes one `transaction` call with a typed insert step and a custom query step whose second step fails, and observes that neither change is committed.
- [ ] For SQLite, Postgres and MySQL, a test runs a custom query written in that engine's SQL in the generated store crate by its name through the host API.

## REQ-SCR-0003: Each script endpoint has a config access level; secrets are opt-in

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST reject a config read by a script endpoint whose config access level is `none`.
- The host API MUST reject a config write by a script endpoint whose config access level is not `read-write`.
- After the host API accepts a config write, a later config read of that key by any script endpoint MUST return the written value.

**MUST NOT statements:**

- The host API MUST NOT return a secret config value to a script endpoint that has not opted in to secrets.

### Rationale

A script endpoint may need config values (ANC-004: "the endpoint may also need access to config variables."), with read-only or read-write access chosen per endpoint (ANC-013: "should have option of read-only or read-write access"). The level `none` is the default so an endpoint gets only the access it declares; secrets need a separate opt-in for the same reason. sc-script has no sc-config dependency, so the host API hands each accepted write to the consumer's `ScriptHost`, which persists it (ruling R17, 2026-12-23). The rules hold for both script kinds (ANC-020).

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test calls config get and set from endpoints with levels `none`, `read` and `read-write` and observes the rejections the statements require.
- [ ] A test sets a key from a `read-write` endpoint and then reads the new value of that key from a different endpoint.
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

## REQ-SCR-0005: Script endpoint calls are timed and capped

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST record the elapsed time of each script endpoint call, labelled with that script endpoint's name.

**MUST NOT statements:**

- sc-script MUST NOT run more simultaneous calls of a script endpoint than that script endpoint's concurrency cap.

### Rationale

ANC-015 makes each endpoint's concurrent-call limit adjustable by the consumer; Rand: "as long as we can adjust the value this is fine". The phase-l intent keeps timing per endpoint so a slow endpoint can be found and ported. Amended 2026-12-23 in phase-l (records pass 1, ruling R7): the timeout and cancel statements moved to REQ-SCR-0012.

### Success Criteria

**Acceptance Criteria:**

- [ ] After one call of a script endpoint, a timing record carrying that endpoint's name and the call's elapsed time exists.
- [ ] With a concurrency cap of 1, a second simultaneous call of the same script endpoint does not start running while the first runs.
- [ ] Changing the consumer's configured concurrency cap changes the number of simultaneous calls that run.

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
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST run each Python script endpoint call in the Python process mode configured for that endpoint.
- A Python worker process MUST handle at most one request at a time.
- sc-script MUST exchange every message with a Python process as JSON lines over that process's stdin and stdout.

**MUST NOT statements:**

- sc-script MUST NOT run Python code inside the sc-runtime daemon process.

### Rationale

ANC-008 decides that Python endpoints run per call or on a worker pool and never embedded; Rand: "option for both process per call, worker pool.  embedded in the daemon seems to be worst performance and most dangerous unless I am missing something." Amended 2026-12-24 by the owner's ruling, Rand 2026-12-24: "All workers calls from one pool, read-only refers to what resources a worker is supplied." There is exactly one worker pool, with a configurable size and no named or per-endpoint pools; an endpoint is configured either for process per call or for that pool. The access mode of an endpoint selects the stores, config and secrets supplied to a worker for each call, not a pool, and a worker holds none of them between calls (REQ-SCR-0011). One request per worker means Python concurrency comes from processes, not threads. JSON lines over stdin and stdout carry the request, host calls and replies, log records, the result and errors.

### Success Criteria

**Acceptance Criteria:**

- [ ] An endpoint configured for process per call starts a new Python process for each call.
- [ ] An endpoint configured for the worker pool runs its calls on the worker pool's Python worker processes.
- [ ] The worker pool never holds more Python worker processes than its configured size.
- [ ] Two simultaneous calls on a pool of one worker run one after the other.
- [ ] Every line a Python process writes to stdout parses as one JSON object.
- [ ] No Python interpreter is loaded into the sc-runtime daemon process.
- [ ] On a worker pool of one worker, a `read-only` endpoint's write attempt is refused, and a following `read-write` endpoint's call on the same worker can write.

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
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The scaffold MUST include the `sc_runtime` package.
- `sc_runtime` MUST expose one Python function for each `ScriptHost` operation.
- `sc_runtime` MUST provide a pytest fixture that supplies a fake host.
- For the same inputs, the fake host MUST return the same results as the in-memory host of `sc_script::testing` for every `ScriptHost` operation other than a custom query.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Phase-l delivers a scaffolded Python helper: "we can do both in mvp if it doesn't take a lot of additional work" (ANC-010). Python test aids match the Rust and Monty ones: "Keep Monty-Python parity in anchors" (ANC-020). A fake host that behaves like the Rust in-memory host lets the same tests describe the endpoint contract in both languages. A custom query is written in the engine's SQL inside the generated store crate, so neither test host can run it; tests stub its results, and the shared case tables leave custom queries out. Amended 2026-12-23 in phase-l (records pass 1, rulings R2).

### Success Criteria

**Acceptance Criteria:**

- [ ] A newly generated project contains `sc_runtime` with no compiled extension module.
- [ ] Each `ScriptHost` operation has a matching function in `sc_runtime`.
- [ ] A pytest test that requests the fixture receives a fake host and runs a script endpoint without a running daemon.
- [ ] One shared case table, with no custom query case, gives the same results against the fake host and against the in-memory host of `sc_script::testing`.
- [ ] A pytest test stubs a custom query's result on the fake host and the script endpoint receives that result.

## REQ-SCR-0010: sc_script::testing contract helper keeps endpoint tests unchanged after a port to Rust

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The sc-script crate MUST provide the module `sc_script::testing`.
- `sc_script::testing` MUST provide an in-memory host.
- A contract test written with `sc_script::testing` MUST run unchanged against a script endpoint and against a Rust endpoint registered under the same name.
- The in-memory host MUST return the result that a test sets for a custom query.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Consumers port endpoints to Rust once they know what is slow: "what I expect the pattern to be is consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust." (ANC-007). Tests that run against either implementation show that the port kept the endpoint contract. A custom query is written in the engine's SQL inside the generated store crate, so the in-memory host cannot run it; tests stub its results, and shared case tables leave custom queries out. Amended 2026-12-23 in phase-l (records pass 1, rulings R2).

### Success Criteria

**Acceptance Criteria:**

- [ ] `sc_script::testing` exports an in-memory host that implements `ScriptHost`.
- [ ] A contract test passes against a Monty script endpoint and against a Python script endpoint.
- [ ] After that endpoint is replaced by a Rust endpoint with the same name, `Req` type and `Resp` type, the same contract test passes with no change to its source.
- [ ] A contract test sets a custom query's result on the in-memory host and the script endpoint receives that result.

## REQ-SCR-0011: Each script endpoint has an access mode that the host enforces

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- A script endpoint whose registration call gives no access mode MUST have the access mode `read-only`.
- The host API MUST fail with a typed error every write call made during a script call of a `read-only` script endpoint.
- The host API MUST serve each script call of a `read-only` script endpoint only through sc-storage `Reader` operations and named read queries.
- A Python worker process MUST hold a store, config or secret only during the script call that sc-script supplied it for.

### Rationale

Rand asked for read-only and read-write workers and calls (ANC-021: "can you set up the concept of 'read-only' workers/calls? I a thinking about setting up read-only and read-write sessions at the http/mcp layer and authentication.  I.e. as a general feature users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier."). The host, not the script, enforces the mode so a script cannot bypass it: a `read-only` call's stores open only read transactions, so a typed CRUD write and a custom query write both fail, and its config access is capped at read whatever its config access level. The rule is the same for Monty and Python (ANC-020). Amended 2026-12-24 by the owner's ruling, Rand 2026-12-24: "All workers calls from one pool, read-only refers to what resources a worker is supplied." All Python workers belong to the one worker pool (REQ-SCR-0007); the access mode selects the stores, config and secrets supplied to a worker for each script call, so a `read-only` call's worker is given no writable store, and a worker keeps nothing between calls that a later call of another mode could use. Showing the mode in the op metadata lets a later HTTP or MCP session layer enforce reader and editor logins; authentication itself is a later phase (ANC-022: "Auth is later phase."). Amended 2026-12-23 in phase-l (records pass 1, ruling R3): a `read-only` call reaches stores only through sc-storage `Reader` operations and named read queries; the op metadata statement moved to REQ-SCR-0013.

### Success Criteria

**Acceptance Criteria:**

- [ ] A script endpoint registered without an access mode runs as `read-only`: its typed insert fails with the typed error.
- [ ] During a script call of a `read-only` script endpoint, every store access goes through a `Reader` operation or a named read query; a named write query fails with the typed error.
- [ ] For each script kind, a `read-only` script endpoint's typed insert, custom write query and config set each fail with the typed error and leave the store and config unchanged, while its reads succeed.
- [ ] A `read-only` script endpoint with config access level `read-write` gets the typed error on config set.
- [ ] After a script call ends, its Python worker process holds no store, config or secret from that call: a following `read-only` call on the same worker gets the typed error on a write.

## REQ-SCR-0012: Script endpoint calls are time-limited and cancellable

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST stop a script endpoint call that runs longer than its call timeout.
- sc-script MUST stop a script endpoint call when its caller cancels it.
- sc-script MUST stop a script endpoint call when its handler future is dropped.
- The registration call MUST reject a call timeout greater than the maximum call timeout its caller passes.

### Rationale

The phase-l intent applies timeout and cancel to script endpoints. The daemon passes `sc_transport::HANDLER_TIMEOUT` as the maximum at registration: a call timeout above it could never take effect, because the transport drops the handler first, so registration rejects it. The caller passes the maximum so that sc-script takes no sc-transport dependency (ruling R15, 2026-12-23). A caller's cancel and the transport's handler timeout both drop the handler future; on that drop a Monty call stops at its next step or host call and a Python worker is killed and replaced. Created 2026-12-23 in phase-l (records pass 1, ruling R7) from the timeout and cancel statements of REQ-SCR-0005.

### Success Criteria

**Acceptance Criteria:**

- [ ] A script that runs longer than its call timeout is stopped and the call returns an error.
- [ ] A call cancelled by its caller is stopped and its script does not run to completion.
- [ ] When a call's handler future is dropped, a Monty call stops at its next host call and a Python call's worker process is killed and replaced; neither script runs to completion.
- [ ] A registration call with a call timeout greater than the maximum its caller passes returns an error and registers no endpoint; one equal to the maximum registers.
- [ ] sc-script has no dependency on sc-transport.

## REQ-SCR-0013: The op metadata of a script endpoint shows its access mode

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The op metadata of a script endpoint MUST show its access mode.

### Rationale

Showing the mode in the op metadata lets a later HTTP or MCP session layer enforce reader and editor logins (ANC-021: "Identifying workers as read-only/read-write would make enforcement much easier."); authentication itself is a later phase (ANC-022: "Auth is later phase."). The mode is published as an MCP tool annotation `readOnlyHint`, an OpenAPI operation extension `x-access-mode` and CLI help, with no metadata registry (ADR-CMD-0002). Created 2026-12-23 in phase-l (records pass 1, ruling R6) from the op metadata statement of REQ-SCR-0011.

### Success Criteria

**Acceptance Criteria:**

- [ ] A script endpoint registered without an access mode shows `read-only` in its MCP tool `readOnlyHint`, its OpenAPI `x-access-mode` extension and its CLI help; one registered as `read-write` shows `read-write`.

## REQ-SCR-0014: The script runtime shuts down every script call and Python worker

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The async shutdown of the script runtime MUST return only after every Monty call has stopped.
- The async shutdown of the script runtime MUST return only after every Python worker process, pooled or per-call, has been reaped.
- After shutdown, a new script endpoint call MUST fail with a typed `ScriptError`.

### Rationale

The application cleanup callback of `run_with_cleanup` (REQ-RT-0026) needs a way to stop script work before the instance lock is released. Python endpoints run in separate worker processes, per call or pooled (ANC-008: "option for both process per call, worker pool."), so a shutdown that left a worker running would leave an orphan process; shutdown kills each worker and reaps it before returning, which prevents that. Calls are capped per endpoint (ANC-015), so the number of calls to stop is bounded. Created 2026-12-23 in phase-l (ruling R14).

### Success Criteria

**Acceptance Criteria:**

- [ ] A deterministic test, with no sleeps, starts a pooled and a per-call Python worker and a Monty call, awaits shutdown, and observes that no worker process remains and the Monty call has stopped when shutdown returns.
- [ ] A test calls a script endpoint after shutdown and observes a typed `ScriptError`.
