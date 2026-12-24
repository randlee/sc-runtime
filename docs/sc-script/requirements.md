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

## REQ-SCR-0002: Monty scripts reach named stores with typed CRUD and custom queries in one pipeline

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- For a Monty script, the host API MUST select a store by its configured store name.
- For a Monty script, the host API MUST provide typed CRUD calls on the selected store.
- For a Monty script, the host API MUST run a custom query by its name through the same storage pipeline as typed CRUD calls.
- For a Monty script, the host API MUST run all steps of one `transaction` call in one storage transaction.

### Rationale

The basic script endpoint does CRUD on one or more databases (ANC-004: "the most basic would do crud operations w/ one or more databases."). A script picks a database by name (ANC-012: "multiple databases: a script picks a store by its configured name"). Custom queries share the storage pipeline (ANC-011: "we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping"). No storage transaction spans a script call, because a storage transaction may be rerun (REQ-STO-0104) and the SQLite store has a single writer (ADR-RUN-0012); a script makes one atomic `transaction` call instead, and reads, logging and config calls run outside it. The consumer writes each custom query in its engine's SQL inside the generated store crate, and sc-script only routes it by name, so there is no portable query layer (NFR-RUN-0204). Amended 2026-12-23 in phase-l (records pass 1, rulings R1, R2). Amended 2026-12-24 (owner, embedded Python): owner rulings 2 and 9 (Rand, 2026-12-24) give Python script calls raw-SQL reader and editor handles instead of this host API and add no CRUD wrapper for Python; this record now covers Monty only, and the Python handles are REQ-SCR-0016.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty test inserts, reads, updates and deletes a row through the host API on a store chosen by name, in a project with two configured stores.
- [ ] A Monty test makes one `transaction` call with a typed insert step and a custom query step whose second step fails, and observes that neither change is committed.
- [ ] For SQLite, Postgres and MySQL, a Monty test runs a custom query written in that engine's SQL in the generated store crate by its name through the host API.

## REQ-SCR-0003: Each script endpoint has a config access level; secrets are opt-in

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST refuse a config read by a script endpoint whose config access level is `none`.
- sc-script MUST accept a config write only from a Monty script endpoint whose config access level is `read-write`.
- After sc-script accepts a config write, a later config read of that key by any script endpoint MUST return the written value.

**MUST NOT statements:**

- sc-script MUST NOT return a secret config value to a script endpoint that has not opted in to secrets.

### Rationale

A script endpoint may need config values (ANC-004: "the endpoint may also need access to config variables."), with read-only or read-write access chosen per endpoint (ANC-013: "should have option of read-only or read-write access"). The level `none` is the default so an endpoint gets only the access it declares; secrets need a separate opt-in for the same reason. sc-script has no sc-config dependency, so it hands each accepted write to the consumer's `ScriptHost`, which persists it (ruling R17, 2026-12-23). Amended 2026-12-24 (owner, embedded Python): owner ruling 2 (Rand, 2026-12-24) gives a Python script call config read only, through its config handle, so config write stays Monty-only; the read and secret rules hold for both script kinds.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test reads config from endpoints with levels `none`, `read` and `read-write` and observes that only the `none` endpoint is refused.
- [ ] A Monty test sets config from endpoints with levels `none`, `read` and `read-write` and observes that only the `read-write` set is accepted; a Python script call's config handle has no write method.
- [ ] A test sets a key from a `read-write` Monty endpoint and then reads the new value of that key from a different endpoint.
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

## REQ-SCR-0007: Python script endpoints run embedded in the daemon on one Python thread pool

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST run each Python script call on a thread of the Python thread pool.
- Without a configured Python thread pool size, the Python thread pool MUST have as many threads as the daemon's sc-storage connection pool has connections.
- When every thread of the Python thread pool is busy, sc-script MUST fail a new Python script call at once with a typed saturation error.
- When a Python script call passes its call timeout, sc-script MUST return a timeout error to the caller while the thread that runs the call keeps running.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner rulings 1, 3, 4 and 5 (Rand, 2026-12-24) replace the separate-process JSON-lines bridge. Python script endpoints run embedded in the daemon process through pyo3; there is no worker process, no JSON-lines wire protocol, no dispatch entry and no vendored Python client package. All Python calls run on one pool of N blocking threads, N configurable with a default of the store's connection-pool size, so each Python call can hold a connection; there are no separate pools by access mode (ruling 9). A full pool fails the call at once instead of queueing it without bound. Python cannot be interrupted safely mid-call, so at the deadline the caller gets its answer and the Python thread runs to completion; this is documented for consumers. Python scripts are trusted code with the same standing as the app's Rust code: a C extension that segfaults, or `os._exit`, can end the daemon (documented); untrusted scripts use Monty. The earlier ruling "read-only refers to what resources a worker is supplied" (Rand, 2026-12-24) still holds (REQ-SCR-0011). Earlier: ANC-008 chose separate processes; the owner reversed that on 2026-12-24.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python script endpoint call runs in the daemon process: the daemon starts no child process for it.
- [ ] With no configured size and a store connection pool of 4, the Python thread pool has 4 threads; with a configured size of 2, it has 2.
- [ ] A deterministic test holds every Python thread busy with controlled blocking scripts and observes that one more call fails at once with the typed saturation error.
- [ ] A deterministic test makes a Python call pass its call timeout, observes the caller receive a timeout error, and then observes the script run to completion on its thread.

## REQ-SCR-0008: The application links CPython, free-threaded by default

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The scaffold MUST build the application binary linked against a free-threaded CPython build by default.
- Python script endpoints MUST run when the application binary is linked against a standard CPython build.

**MUST NOT statements:**

- Running a Python script endpoint MUST NOT require uv.
- The scaffold MUST NOT require a Python wheel.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner rulings 4 and 9 (Rand, 2026-12-24) replace the uv-by-default environment control. Python runs embedded in the daemon through pyo3 (REQ-SCR-0007), so the application links CPython itself and needs no separate interpreter, uv, maturin or wheel. Free-threaded CPython (3.14+ or 3.15t) is the template default because Python calls run on several threads at once; the pyo3 module declares that it does not need the GIL and its handle types are `Send + Sync`. Standard (GIL) builds keep working, with Python calls serialised by the GIL. maturin is only used to build wheels, so with no wheel requirement there is no maturin step. Monty scripts need no CPython (ANC-020 allowed difference). Earlier: ANC-009 chose uv as the default environment manager.

### Success Criteria

**Acceptance Criteria:**

- [ ] A newly generated project builds, with default settings, an application binary that reports a free-threaded CPython (`sys._is_gil_enabled()` is false in a Python script call).
- [ ] The same project built against a standard CPython build passes its Python script endpoint tests.
- [ ] A generated project builds and serves a Python script endpoint on a host without uv on `PATH`.
- [ ] A generated project's build produces no Python wheel and runs no maturin step.

## REQ-SCR-0009: The scaffold ships a typed sc_runtime stub and strictly type-checked example scripts

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The scaffold MUST include the typed stub `sc_runtime.pyi`.
- `pyright --strict` MUST report no errors for every example script of the scaffold.
- The scaffold's `just lint` recipe MUST run `pyright --strict` on `scripts/`.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner ruling 8 (Rand, 2026-12-24) replaces the scaffolded pure-Python `sc_runtime` helper, its pytest fixture and its fake host. Python now runs embedded through pyo3 (REQ-SCR-0007), so the `sc_runtime` module is provided by the daemon at run time and the scaffold ships only its typed stub, which declares the reader, editor, config and log handles a Python script call receives (REQ-SCR-0011). Fully annotated examples that pass `pyright --strict` show authors the typed handles; an author may turn the strict check off for their own scripts, but the examples must pass it. Easy test support stays an MVP goal (ANC-006); endpoint contract tests use `sc_script::testing` (REQ-SCR-0010).

### Success Criteria

**Acceptance Criteria:**

- [ ] A newly generated project contains `sc_runtime.pyi` declaring the reader, editor, config and log handle types.
- [ ] `pyright --strict scripts/` exits 0 in a newly generated project.
- [ ] The generated `justfile`'s `lint` recipe runs `pyright --strict` on `scripts/`, and a type error added to an example script makes `just lint` fail.

## REQ-SCR-0010: sc_script::testing contract helper keeps endpoint tests unchanged after a port to Rust

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- `sc_script::testing` MUST provide the in-memory host `MemoryHost`.
- A contract test written with `sc_script::testing` MUST run unchanged against a Monty script endpoint and against a Rust endpoint registered under the same name.
- `MemoryHost` MUST return the result that a test sets for a custom query.
- A Python script call run in-process against `MemoryHost` MUST receive from its store handles the result a test set with `stub_sql`.

### Rationale

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Consumers port endpoints to Rust once they know what is slow (ANC-007: "consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust."). Tests that run against either implementation show that the port kept the endpoint contract. A custom query is written in the engine's SQL inside the generated store crate, so the in-memory host cannot run it; tests stub its results, and shared case tables leave custom queries out. Amended 2026-12-23 in phase-l (records pass 1, rulings R2). Amended 2026-12-24 (owner, embedded Python): owner rulings 2 and 8 (Rand, 2026-12-24) remove the Python fake host. The contract helper runs the case table through `GuardedHost` over `MemoryHost` for Monty and Rust endpoints. Python endpoints, which receive raw-SQL handles (REQ-SCR-0016), are tested in-process against `MemoryHost`: a test sets results with `stub_sql` and reads the statements a script ran from `sql_log`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `sc_script::testing` exports `MemoryHost`, which implements `ScriptHost`.
- [ ] A contract test passes against a Monty script endpoint through `GuardedHost` over `MemoryHost`.
- [ ] After that endpoint is replaced by a Rust endpoint with the same name, `Req` type and `Resp` type, the same contract test passes with no change to its source.
- [ ] A contract test sets a custom query's result on `MemoryHost` and the Monty script endpoint receives that result.
- [ ] A Python test stubs a `SELECT` with `stub_sql`, runs a Python script endpoint in-process against `MemoryHost`, observes the script receive the stubbed rows, and finds the statement and its parameters in `sql_log`.

## REQ-SCR-0011: Each script endpoint has an access mode that sets what each call is given

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- A script endpoint whose registration call gives no access mode MUST have the access mode `read-only`.
- During a script call of a `read-only` Monty script endpoint, the host API MUST fail every write call with a typed error.
- A Python script call MUST hold a store handle, config or secret only during the script call that sc-script supplied it for.

**MUST NOT statements:**

- sc-script MUST NOT give an editor handle to a Python script call of a `read-only` script endpoint.

### Rationale

Rand asked for read-only and read-write workers and calls (ANC-021: "can you set up the concept of 'read-only' workers/calls? I a thinking about setting up read-only and read-write sessions at the http/mcp layer and authentication.  I.e. as a general feature users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier."). Owner ruling, Rand 2026-12-24: "All workers calls from one pool, read-only refers to what resources a worker is supplied." Amended 2026-12-24 (owner, embedded Python): owner ruling 2 (Rand, 2026-12-24): "If I pass a read-only db connection to the python method, it is read-only -> done." A Python call's access mode is the handle it is supplied: a reader handle runs SQL only in a read-only database transaction, so the database itself refuses a write (SQLite through the read-only raw read of REQ-DBSQ-0101, Postgres and MySQL through the read-only transaction mode of REQ-DBSX-0005); no SQL parsing and no host-side check is needed for Python. Monty keeps the `GuardedHost` check, which fails a write call of a `read-only` call with a typed error before it reaches a store. All Python calls share one thread pool (REQ-SCR-0007) and nothing supplied to a call outlives it, so a later call of another mode cannot reuse it. Showing the mode in the op metadata (REQ-SCR-0013) lets a later HTTP or MCP session layer enforce reader and editor logins; authentication itself is a later phase (ANC-022: "Auth is later phase."). The rule is the same for both script kinds in effect (ANC-020).

### Success Criteria

**Acceptance Criteria:**

- [ ] A script endpoint registered without an access mode runs as `read-only`.
- [ ] A Python script call of a `read-only` script endpoint receives a reader handle for each store and no editor handle; an `UPDATE` run through the reader handle fails with the database's read-only error on SQLite, Postgres and MySQL and leaves the store unchanged, while its `SELECT` succeeds.
- [ ] A `read-only` Monty script endpoint's typed insert, custom write query and config set each fail with the typed error and leave the store and config unchanged, while its reads succeed.
- [ ] A handle kept by a Python script past the end of its call fails when used after the call has returned.

## REQ-SCR-0012: Monty script calls are time-limited and cancellable

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST stop a Monty script call that runs longer than its call timeout.
- sc-script MUST stop a Monty script call when its caller cancels it.
- sc-script MUST stop a Monty script call when its handler future is dropped.
- The registration call MUST reject a call timeout greater than the maximum call timeout its caller passes.

### Rationale

The phase-l intent applies timeout and cancel to script endpoints. The daemon passes `sc_transport::HANDLER_TIMEOUT` as the maximum at registration: a call timeout above it could never take effect, because the transport drops the handler first, so registration rejects it. The caller passes the maximum so that sc-script takes no sc-transport dependency (ruling R15, 2026-12-23). A caller's cancel and the transport's handler timeout both drop the handler future; on that drop a Monty call stops at its next step or host call. Created 2026-12-23 in phase-l (records pass 1, ruling R7) from the timeout and cancel statements of REQ-SCR-0005. Amended 2026-12-24 (owner, embedded Python): owner ruling 5 (Rand, 2026-12-24): a Python script call runs embedded on a pool thread that cannot be stopped safely, so at its deadline the caller gets a timeout error and the thread runs to completion (REQ-SCR-0007); there is no Python worker to kill or replace. The registration limit applies to both script kinds.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty script that runs longer than its call timeout is stopped and the call returns an error.
- [ ] A Monty call cancelled by its caller is stopped and its script does not run to completion.
- [ ] When a Monty call's handler future is dropped, the call stops at its next host call and the script does not run to completion.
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

## REQ-SCR-0014: The script runtime shuts down every Monty and Python script call

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The async shutdown of the script runtime MUST return only after every Monty call has stopped.
- The async shutdown of the script runtime MUST return once every Python script call has returned or the shutdown grace period has elapsed, whichever comes first.
- When the shutdown grace period elapses, the async shutdown MUST log the name of each script endpoint whose Python script call is still running.
- After shutdown, a new script endpoint call MUST fail with a typed `ScriptError`.

### Rationale

The application cleanup callback of `run_with_cleanup` (REQ-RT-0026) needs a way to stop script work before the instance lock is released. Amended 2026-12-24 (owner, embedded Python): Python script calls run embedded on the Python thread pool (REQ-SCR-0007), and a Python thread is not killed when its call times out, so shutdown waits for every in-flight Python call on the pool threads to return; a script still running would otherwise use stores after the cleanup callback closes them. Calls are capped per endpoint (ANC-015), so the number of calls to wait for is bounded. Created 2026-12-23 in phase-l (ruling R14). Amended 2026-12-24 (architect, pyr, plan critical review run-phase-l-ph-s4-c3): a Python thread cannot be stopped, so an unbounded wait would let a runaway script hang shutdown; `PythonEngine::shutdown` waits up to the builder's `shutdown_grace` (default 10 s, through `tokio::time::timeout_at`), logs the endpoints still running, and returns; the remaining threads end when the process exits (ADR-RUN-0034 point 15).

### Success Criteria

**Acceptance Criteria:**

- [ ] A deterministic test, with no sleeps, starts a Python script call held on a controlled latch and a Monty call, awaits shutdown, releases the latch, and observes that shutdown returns only after the Python call has returned and the Monty call has stopped.
- [ ] A deterministic test with a controlled clock holds a Python call on a latch that is never released, advances time past a shutdown grace of 10 s, and observes that shutdown returns and logs that call's endpoint name.
- [ ] A test calls a script endpoint after shutdown and observes a typed `ScriptError`.

## REQ-SCR-0015: Scripts read the application's live data through named objects and host functions

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST pass to a Python script call that names it the object the application registered under that name with `python_object`.
- A Monty script MUST be able to call by its name a host function the application registered with `host_fn`.
- A Python script call MUST read the current state of a registered object, including changes the application made after registering it.
- `python_object` MUST accept only an object whose type is `Send + Sync`.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner ruling 7 (Rand, 2026-12-24): app data available to scripts is a core use case, with the same model for both engines. For Python, the application registers a named Rust object wrapped as a pyo3 class once at startup (`python_object(name, obj)`); each Python call can receive it by name and reads the live object, with no copy. The object must be `Send + Sync` because Python calls run on several pool threads at once (REQ-SCR-0007). For Monty, the application registers named host functions (`host_fn(name, f)`) on the runtime builder; a Monty script calls them, and they read the live data on the Rust side and return a value. Both engines keep Monty-Python parity of capability (ANC-020).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers an object with `python_object("app", obj)`, calls a Python script endpoint that asks for `app`, and observes the script read a field of `obj`.
- [ ] A test changes `obj` after registration and observes the next Python call read the changed value.
- [ ] A test registers `host_fn("count", f)` and observes a Monty script call `count` and receive `f`'s return value.
- [ ] A `python_object` call with a type that is not `Sync` fails to compile.

## REQ-SCR-0016: Python script calls run raw SQL through reader and editor handles

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The `query(sql, params)` method of every store handle MUST return the result rows of its SQL statement.
- The `execute(sql, params)` method of an editor handle MUST return the number of rows its SQL statement affected.
- The `transaction(statements)` method of an editor handle MUST run every statement of its list in one database transaction.
- Every store handle MUST run its SQL on the daemon's sc-storage connection pool.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner ruling 2 (Rand, 2026-12-24): a Python script function receives handles, not a protocol: per store a `reader` (read-only) or an `editor` (read-write), with `reader.query`, `editor.query`, `editor.execute` and `editor.transaction`. Handles run raw SQL through the daemon's own sc-storage connection pool, the one pool Rust operations use, so there is no second pool and no credentials are passed to Python. Coordinator direction (2026-12-24) on the owner's rulings: `editor.transaction` takes a list of statements and runs them as one batch, not as an interactive block, because sc-storage may replay a transaction from its start after a conflict (REQ-STO-0104) and a batch can be replayed without rerunning Python code. Ruling 9: there is no CRUD wrapper API for Python. Parameters are bound, never interpolated (REQ-DBSQ-0101, REQ-DBSX-0004). Read-only enforcement by the database is REQ-SCR-0011 and REQ-DBSX-0005. Split from REQ-SCR-0002 on 2026-12-24.

### Success Criteria

**Acceptance Criteria:**

- [ ] On SQLite, Postgres and MySQL, a Python script calls `reader.query` and `editor.query` with a parameterised `SELECT` and receives the matching rows.
- [ ] On each engine, `editor.execute` of an `UPDATE` of N rows returns N.
- [ ] On each engine, `editor.transaction` with an `INSERT` and a failing second statement leaves neither change; with two valid statements it commits both.
- [ ] A test with a connection pool of size 1 observes that a Python handle's statement waits for the same pool connection a Rust operation holds, and the daemon opens no other database connection.

## REQ-SCR-0017: App data registered for scripts carries a mutating flag and a unique name

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Each app data registration MUST include a `mutating` flag.
- A mutating app host function called by a script call of a `read-only` script endpoint MUST return `AccessDenied`.
- Building the script runtime MUST fail with `InvalidArgument` when an app data name is not unique or is a reserved name.

**MUST NOT statements:**

- sc-script MUST NOT put a mutating app object in `ctx.objects` of a script call of a `read-only` script endpoint.

### Rationale

Amended 2026-12-24 (architect, pyr, plan critical review run-phase-l-ph-s4-c3): the access mode of an endpoint (REQ-SCR-0011) must also cover the app data scripts can reach (REQ-SCR-0015), or a `read-only` call could change app state through a registered object or host function. The application marks each one as mutating when it registers it; a `read-only` call never sees a mutating Python object and gets `AccessDenied` from a mutating Monty host function. A name used twice, or one that collides with a name sc-script reserves, would make which object a script receives ambiguous, so it is refused when the runtime is built rather than at call time (ADR-RUN-0034 point 8).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python script call of a `read-only` endpoint finds a mutating app object absent from `ctx.objects` and a non-mutating one present; a `read-write` endpoint's call finds both.
- [ ] A Monty script call of a `read-only` endpoint calling a mutating app host function receives `AccessDenied`; a non-mutating one returns its value.
- [ ] Registering two app objects with the same name, or one with a reserved name, makes the runtime build return `InvalidArgument`.

## REQ-SCR-0018: Python interpreter support and host calls after cancel

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Building the application binary with `script_endpoints` true MUST fail against a CPython older than 3.14.
- At startup, sc-script MUST log whether the GIL is enabled.
- Once a Python script call's token is cancelled or its deadline has passed, every host call from that script MUST fail with `sc_runtime.HostError('cancelled')` without reaching the host.

### Rationale

Amended 2026-12-24 (architect, pyr, plan critical review run-phase-l-ph-s4-c3): sc-script supports CPython 3.14 and later in both the standard and the free-threaded build (REQ-SCR-0008), and CI runs the Python engine tests on both 3.14 and 3.14t. `PythonEngine::build` logs `sys._is_gil_enabled()` because an imported C extension can re-enable the GIL; calls then still work but run one at a time, which is documented, not refused. A timed-out Python thread keeps running (REQ-SCR-0007); its per-call host-call task is owned by the run future and dropped with it, and every later host call fails at once, so a timed-out script cannot commit writes after its caller is answered (ADR-RUN-0034 points 6 and 14).

### Success Criteria

**Acceptance Criteria:**

- [ ] Building a generated project with `script_endpoints` true against CPython 3.13 fails; against 3.14 and 3.14t it succeeds.
- [ ] The startup log of a daemon on 3.14t says the GIL is disabled, and on 3.14 says it is enabled.
- [ ] A deterministic test lets a Python call pass its deadline while held on a latch, releases the latch, and observes that the script's next `editor.execute` raises `HostError('cancelled')` and the store is unchanged.
