## REQ-SCR-0001: Script endpoints register through a typed shim for both script kinds

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Each script endpoint MUST be declared by one registration call.
- The registration call MUST register the script endpoint through `sc_command::Ops::add_with_access` with a `Surfaces` value.
- The registration call MUST accept a script of either script kind.
- The registration call MUST accept an access mode for the script endpoint.

### Rationale

A consumer serves an endpoint implemented in a script (ANC-001: "one of the goals of sc-runtime it rapid development of python-rust apps."). Both kinds are supported (ANC-002: "python and monty"; ANC-020: "Keep Monty-Python parity in anchors"). Phase-l registers endpoints with a typed Rust shim, one line per endpoint; a config-only declaration is a later phase (ANC-003: "Typed shim, then config (Recommended)"). Registering through `sc_command::Ops::add` puts the endpoint on CLI, HTTP and MCP with a schema derived from the Rust request and response types, as for any other command. The `Surfaces` value selects the HTTP and MCP surfaces exactly as it does for a Rust operation, and the access mode given at registration is published as op metadata (an MCP `readOnlyHint` annotation, an OpenAPI `x-access-mode` extension and CLI help) without a separate metadata registry (ADR-CMD-0002). Amended 2026-12-23 in phase-l (records pass 1, rulings R5, R6). Amended 2026-12-24 in phase-l (architect ruling pyr, plan gate run-phase-l.37/.45): registration uses `sc_command::Ops::add_with_access`, the sibling of `Ops::add` that takes an `AccessMode`; the signature of `Ops::add` is unchanged. The template's `service` crate exposes one plain async handler function per script op and does not depend on the `server` feature of sc-command; the daemon, which has that feature, registers those handlers with `add_with_access` (ADR-RUN-0034 points 2 and 7).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers a Monty script endpoint and a Python script endpoint, one registration call each, and calls each over CLI, HTTP and MCP.
- [ ] The MCP tool schema of a registered script endpoint matches the schema of its Rust request type.
- [ ] A script endpoint registered with a `Surfaces` value that disables MCP has an HTTP route and no MCP tool.
- [ ] A script endpoint registered with access mode `read-write` shows `read-write` in its MCP tool annotation, OpenAPI operation and CLI help.

## REQ-SCR-0002: A Monty script endpoint takes JSON input, returns JSON output and reaches the app only through app host functions

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST pass the request of each Monty script call to its Monty script as JSON input.
- sc-script MUST return the JSON output of the Monty script as the response of the Monty script call.

**MUST NOT statements:**

- sc-script MUST NOT register a host function of its own for Monty scripts.

### Rationale

Amended 2026-12-24 (owner recut 2, Rand: "you only need to define the calling api for monty. this is overspecified."), ruling 1: for Monty, sc-script defines only the calling API. An endpoint names a Monty script (REQ-SCR-0001); JSON input goes in and JSON output comes out; timeout and cancel are REQ-SCR-0012; the access mode is op metadata (REQ-SCR-0013). Anything else a Monty script uses comes from host functions the application registers on `MontyRunner` (REQ-SCR-0015), each with a mutating flag (REQ-SCR-0017). sc-script provides no built-in Monty storage, config or log host calls. Earlier versions of this record gave Monty typed CRUD calls, named custom queries and a `transaction` call (ANC-004, ANC-011, ANC-012, rulings R1, R2); the recut drops them: an app that wants a Monty script to reach a store registers host functions for it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty script endpoint called with a JSON request receives that JSON as its input and its returned value is the call's JSON response.
- [ ] A Monty script that calls a host function name the application did not register fails with an unknown-function error; sc-script registers no host function names of its own.

## REQ-SCR-0003: Each script endpoint has a config access level; secrets are opt-in

**Status:** Deprecated
**Version:** 0.4.0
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

Deprecated 2026-12-24 by the owner's recut 2 (Rand: "you only need to define the calling api for monty. this is overspecified."): config access levels and the secrets opt-in are dropped from phase l; sc-script gives scripts no built-in config API, and an app that wants a script to read config passes it as an app object or app host function (REQ-SCR-0015). The statements below are kept for history and are not phase-l obligations.

A script endpoint may need config values (ANC-004: "the endpoint may also need access to config variables."), with read-only or read-write access chosen per endpoint (ANC-013: "should have option of read-only or read-write access"). The level `none` is the default so an endpoint gets only the access it declares; secrets need a separate opt-in for the same reason. sc-script has no sc-config dependency, so it hands each accepted write to the consumer's `ScriptHost`, which persists it (ruling R17, 2026-12-23). Amended 2026-12-24 (owner, embedded Python): owner ruling 2 (Rand, 2026-12-24) gives a Python script call config read only, through its config handle, so config write stays Monty-only; the read and secret rules hold for both script kinds.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test reads config from endpoints with levels `none`, `read` and `read-write` and observes that only the `none` endpoint is refused.
- [ ] A Monty test sets config from endpoints with levels `none`, `read` and `read-write` and observes that only the `read-write` set is accepted; a Python script call's config handle has no write method.
- [ ] A test sets a key from a `read-write` Monty endpoint and then reads the new value of that key from a different endpoint.
- [ ] A test reads a secret key from an endpoint without the secrets opt-in and observes no value returned.

## REQ-SCR-0004: Script calls get injected logging with request id and trace context

**Status:** Deprecated
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The host API MUST give each script call a logger that writes to the sc-observability canonical log.
- Each log record that a script call writes MUST carry the request id of that script call.
- The host API MUST carry the trace context of each script call.

### Rationale

Deprecated 2026-12-24 by the owner's recut 2 (Rand: "you only need to define the calling api for monty. this is overspecified."): built-in script logging with request id is dropped from phase l; Monty scripts log through app host functions, and Python scripts may use Python logging or an app object. The statements below are kept for history and are not phase-l obligations.

Logging is injected by the daemon, and OpenTelemetry follows once sc-observability supports it (ANC-005: "we definantly want logging injected and otel when sc-observability is improved."). Carrying the trace context now lets OpenTelemetry propagate later without a host API change. Both script kinds get the same logging (ANC-020: "Keep Monty-Python parity in anchors").

### Success Criteria

**Acceptance Criteria:**

- [ ] For each script kind, a test calls a script endpoint that logs one line and finds that line in the canonical log with the call's request id.
- [ ] A test reads the trace context from the host API inside a script call and finds the caller's trace id.

## REQ-SCR-0005: Script endpoint calls are timed

**Status:** Deprecated
**Version:** 0.4.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST record the elapsed time of each script endpoint call, labelled with that script endpoint's name.

### Rationale

Deprecated 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): per-endpoint timing hooks are dropped; no other record needs them. The statements below are kept for history and are not phase-l obligations.

The phase-l intent keeps timing per endpoint so a slow endpoint can be found and ported. Amended 2026-12-23 in phase-l (records pass 1, ruling R7): the timeout and cancel statements moved to REQ-SCR-0012. Amended 2026-12-24 (owner recut 2, Rand: "you only need to define the calling api for monty. this is overspecified."), ruling 5: per-endpoint concurrency caps are dropped from phase l, because the Python thread pool bounds load (REQ-SCR-0007); per-endpoint timing stays, delivered through the Timing callback.

### Success Criteria

**Acceptance Criteria:**

- [ ] After one call of a script endpoint, a timing record carrying that endpoint's name and the call's elapsed time exists.

## REQ-SCR-0006: Script endpoints hot-reload by content hash at call time

**Status:** Deprecated
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- When `scripts.reload` is enabled and a script file's content hash differs from the loaded script's hash at the start of a call, sc-script MUST run that call with the current file content.
- In debug builds, `scripts.reload` MUST default to enabled.
- In release builds, `scripts.reload` MUST default to disabled.

**MUST NOT statements:**

- sc-script MUST NOT use a file watcher to detect script changes.

### Rationale

Deprecated 2026-12-24 by the owner's recut 2 (Rand: "you only need to define the calling api for monty. this is overspecified."): hot reload is dropped from phase l; a changed script takes effect when the daemon restarts. The statements below are kept for history and are not phase-l obligations.

ANC-014 requires hot reload for script endpoints; Rand: "why no hot relead? Is that difficult? ... 8. yes". Checking the content hash at call time needs no watcher thread and no file events, and release builds skip the check unless the consumer enables it.

### Success Criteria

**Acceptance Criteria:**

- [ ] In a debug build, editing a script file and calling its endpoint again returns the edited script's result without a restart.
- [ ] In a release build with default configuration, the same edit does not change the result.
- [ ] With `scripts.reload` disabled, the same edit does not change the result.

## REQ-SCR-0007: Python script endpoints run embedded in the daemon on one Python thread pool

**Status:** Proposed
**Version:** 0.5.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST run each Python script call on a thread of the Python thread pool.
- The Python thread pool MUST have the number of threads the application sets.
- When every thread of the Python thread pool is busy, sc-script MUST fail a new Python script call at once with an `sc_error::Error` whose `ScriptError::of` value is `Busy`.
- When a Python script call passes its call timeout, sc-script MUST return to the caller an `sc_error::Error` whose `ScriptError::of` value is `Timeout`, while the thread that runs the call keeps running.

### Rationale

Amended 2026-12-27 (owner, phase-m, ANC-002, D37; table per D32): a saturated pool and a passed call timeout are the `Busy` and `Timeout` rows of the `ScriptError` table in [REQ-SCR-0019](#req-scr-0019-script-failures-reach-the-caller-as-sc-error-codes), both class `UNAVAILABLE`.

Amended 2026-12-24 (owner, embedded Python): owner rulings 1, 3, 4 and 5 (Rand, 2026-12-24) replace the separate-process JSON-lines bridge. Python script endpoints run embedded in the daemon process through pyo3; there is no worker process, no JSON-lines wire protocol, no dispatch entry and no vendored Python client package. All Python calls run on one pool of N blocking threads, N set by the application; there are no separate thread pools by access mode (ruling 9; the read-only database pool of REQ-SCR-0011 is a connection pool, not a thread pool). A full pool fails the call at once instead of queueing it without bound. Python cannot be interrupted safely mid-call, so at the deadline the caller gets its answer and the Python thread runs to completion; this is documented for consumers. Python scripts are trusted code with the same standing as the app's Rust code: a C extension that segfaults, or `os._exit`, can end the daemon (documented); untrusted scripts use Monty. The earlier ruling "read-only refers to what resources a worker is supplied" (Rand, 2026-12-24) still holds (REQ-SCR-0011). Earlier: ANC-008 chose separate processes; the owner reversed that on 2026-12-24. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the application sets the thread count; there is no default tied to the store's connection-pool size.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python script endpoint call runs in the daemon process: the daemon starts no child process for it.
- [ ] An application that sets 2 threads gets a Python thread pool of 2 threads; one that sets 5 gets 5.
- [ ] A deterministic test holds every Python thread busy with controlled blocking scripts and observes that one more call fails at once and that `ScriptError::of` on the returned `sc_error::Error` is `Some(ScriptError::Busy)`.
- [ ] A deterministic test makes a Python call pass its call timeout, asserts that `ScriptError::of` on the `sc_error::Error` the caller receives is `Some(ScriptError::Timeout)`, and then observes the script run to completion on its thread.

## REQ-SCR-0008: The template CI runs the Python endpoint tests on free-threaded CPython

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The template CI MUST run the Python script endpoint tests on CPython 3.14t.

**MUST NOT statements:**

- Running a Python script endpoint MUST NOT require uv.
- The scaffold MUST NOT require a Python wheel.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner rulings 4 and 9 (Rand, 2026-12-24) replace the uv-by-default environment control. Python runs embedded in the daemon through pyo3 (REQ-SCR-0007), so the application links CPython itself and needs no separate interpreter, uv, maturin or wheel. Free-threaded CPython is the build CI proves because Python calls run on several threads at once. Monty scripts need no CPython (ANC-020 allowed difference). Earlier: ANC-009 chose uv as the default environment manager. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the CI build on CPython 3.14t replaces the default-build and standard-build statements, the GIL-build and `sys._is_gil_enabled` checks are dropped, and pyo3 enforces its own CPython version floors. The no-uv and no-wheel statements are kept, because they are the owner's rulings 4 and 9 (Rand, 2026-12-24). CI installs CPython 3.14t under REQ-RUN-0392.

### Success Criteria

**Acceptance Criteria:**

- [ ] The template CI run for a generated project with `script_endpoints` true builds the project and runs its Python script endpoint tests on CPython 3.14t, and the run fails when one of those tests fails.
- [ ] A generated project builds and serves a Python script endpoint on a host without uv on `PATH`.
- [ ] A generated project's build produces no Python wheel and runs no maturin step.

## REQ-SCR-0009: The scaffold's example Python scripts pass `pyright --strict`

**Status:** Proposed
**Version:** 0.5.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- `pyright --strict` MUST report no errors for every example script of the scaffold.
- The scaffold's example script endpoint MUST receive the application's config and logger as app objects.
- The scaffold's `just lint` recipe MUST run `pyright --strict` on `scripts/`.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner ruling 8 (Rand, 2026-12-24) replaces the scaffolded pure-Python `sc_runtime` helper, its pytest fixture and its fake host. Python now runs embedded through pyo3 (REQ-SCR-0007), so the `sc_runtime` module is provided by the daemon at run time and the scaffold ships only its typed stub, which declares the `ctx` value, `Reader` and `Editor` that a Python script function `handle(input, ctx)` receives (REQ-SCR-0016). Fully annotated examples that pass `pyright --strict` show authors the typed handles; an author may turn the strict check off for their own scripts, but the examples must pass it. Amended 2026-12-24 (owner recut 2, Rand: "you only need to define the calling api for monty. this is overspecified."): the stub declares no config or log API, because sc-script provides none to scripts. Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the scaffold ships no `sc_runtime` stub, because a Python script receives only `handle(input, conn, objects)`; pyright stays for the examples. Recut 3 addendum (Rand: "you don't need to write wrappers for everything. you act like this is a plug-in. consumer is using the template and writing a custom app w/ it... make it extremely flexable and extensible."): sc-script defines no config, log or storage API, so the example passes the app's own config and logger as ordinary app objects to show the pattern.

### Success Criteria

**Acceptance Criteria:**

- [ ] `pyright --strict scripts/` exits 0 in a newly generated project.
- [ ] The example script endpoint of a newly generated project reads a config value and writes a log line through objects named in its `objects` argument.
- [ ] The generated `justfile`'s `lint` recipe runs `pyright --strict` on `scripts/`, and a type error added to an example script makes `just lint` fail.

## REQ-SCR-0010: sc_script::testing contract helper keeps endpoint tests unchanged after a port to Rust

**Status:** Deprecated
**Version:** 0.4.0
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

Deprecated 2026-12-24 by the owner's recut 2 (Rand: "you only need to define the calling api for monty. this is overspecified."): the case-table contract helper `sc_script::testing` is dropped from phase l. The statements below are kept for history and are not phase-l obligations.

Easy test support is an MVP goal: "and setting up easy test support is a mvp goal." (ANC-006). Consumers port endpoints to Rust once they know what is slow (ANC-007: "consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust."). Tests that run against either implementation show that the port kept the endpoint contract. A custom query is written in the engine's SQL inside the generated store crate, so the in-memory host cannot run it; tests stub its results, and shared case tables leave custom queries out. Amended 2026-12-23 in phase-l (records pass 1, rulings R2). Amended 2026-12-24 (owner, embedded Python): owner rulings 2 and 8 (Rand, 2026-12-24) remove the Python fake host. The contract helper runs the case table through `GuardedHost` over `MemoryHost` for Monty and Rust endpoints. Python endpoints, which receive raw-SQL handles (REQ-SCR-0016), are tested in-process against `MemoryHost`: a test sets results with `stub_sql` and reads the statements a script ran from `sql_log`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `sc_script::testing` exports `MemoryHost`, which implements `ScriptHost`.
- [ ] A contract test passes against a Monty script endpoint through `GuardedHost` over `MemoryHost`.
- [ ] After that endpoint is replaced by a Rust endpoint with the same name, `Req` type and `Resp` type, the same contract test passes with no change to its source.
- [ ] A contract test sets a custom query's result on `MemoryHost` and the Monty script endpoint receives that result.
- [ ] A Python test stubs a `SELECT` with `stub_sql`, runs a Python script endpoint in-process against `MemoryHost`, observes the script receive the stubbed rows, and finds the statement and its parameters in `sql_log`.

## REQ-SCR-0011: A script endpoint is `read-only` unless registered otherwise

**Status:** Proposed
**Version:** 0.7.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- A script endpoint whose registration call gives no access mode MUST have the access mode `read-only`.

### Rationale

Rand asked for read-only and read-write calls (ANC-021: "can you set up the concept of 'read-only' workers/calls? ... users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier."). Owner ruling, Rand 2026-12-24: "read-only refers to what resources a worker is supplied." Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): sc-script makes no access checks. A Python call of a `read-only` endpoint gets the read-only connection the application supplies (REQ-SCR-0016), and read-only means that connection itself is read-only: SQLite opened with `mode=ro`, or a Postgres or MySQL role with only read privileges, so the server refuses writes with no SQL parsing and no guard. For Monty, the application chooses which host functions to register. The mode is published in the op metadata (REQ-SCR-0013), so a later HTTP or MCP session layer can enforce reader and editor logins (ANC-022: "Auth is later phase."). Earlier statements on store handles, `Editor` refusal and handle lifetime are withdrawn.

### Success Criteria

**Acceptance Criteria:**

- [ ] A script endpoint registered without an access mode shows `read-only` in its op metadata, and its Python calls receive the read-only connection.

## REQ-SCR-0012: Monty script calls are time-limited and cancellable

**Status:** Proposed
**Version:** 0.6.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST stop a Monty script call when its caller cancels it.
- sc-script MUST stop a Monty script call when its handler future is dropped.

**MUST NOT statements:**

- When a Monty script call passes its call timeout, its script MUST NOT run to completion.

### Rationale

The phase-l intent applies timeout and cancel to script endpoints. The call timeout is set per endpoint with `ScriptEndpoint::timeout(Duration)`; when unset it is `DEFAULT_TIMEOUT`, 10 seconds, and there is no registration-time limit (architect ruling, pyr, 2026-12-24). Monty enforces its own duration limit: monty-invoke sets `ResourceLimits::max_feed_duration` from the job deadline, so a pure-compute Monty loop that makes no host call is also stopped at the call timeout. A caller's cancel and the transport's handler timeout both drop the handler future; on that drop a Monty call stops at its next step or host call. Created 2026-12-23 in phase-l (records pass 1, ruling R7) from the timeout and cancel statements of REQ-SCR-0005. Amended 2026-12-24 (owner, embedded Python): owner ruling 5 (Rand, 2026-12-24): a Python script call runs embedded on a pool thread that cannot be stopped safely, so at its deadline the caller gets a timeout error and the thread runs to completion (REQ-SCR-0007); there is no Python worker to kill or replace. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the registration limit on the call timeout (ruling R15) is dropped; a call timeout above the transport's handler timeout simply never takes effect.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Monty endpoint built with `ScriptEndpoint::timeout` set to 100 ms runs a script that loops forever; the call returns an error and the script does not run to completion.
- [ ] An endpoint with no `ScriptEndpoint::timeout` call has the call timeout `DEFAULT_TIMEOUT`, 10 seconds.
- [ ] A Monty call cancelled by its caller is stopped and its script does not run to completion.
- [ ] When a Monty call's handler future is dropped, the call stops at its next host call and the script does not run to completion.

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

## REQ-SCR-0014: `MontyRunner::shutdown` stops Monty calls and refuses later calls

**Status:** Proposed
**Version:** 0.8.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `ScriptError` is the enum that
sc-script declares with `sc_error::error_codes!`, and calls fail with
`sc_error::Error`.

Amended 2026-12-27 (decision D87): a Monty call in flight when
`MontyRunner::shutdown` is called ends with `INVOKE.CANCELLED`; a Monty call
made after shutdown ends with `SCRIPT.SHUT_DOWN`.

**MUST statements:**

- `MontyRunner::shutdown` MUST return only after every Monty call has stopped.
- A Monty call in flight when `MontyRunner::shutdown` is called MUST fail with an error whose code is `INVOKE.CANCELLED`.
- After `MontyRunner::shutdown` returns, a new Monty call MUST fail with an `sc_error::Error` whose `ScriptError::of` value is `ShutDown`.

### Rationale

The application cleanup callback of `run_with_cleanup` (REQ-RT-0026) needs a way to stop script work before the instance lock is released. Created 2026-12-23 in phase-l (ruling R14). Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."), ruling 3: the shutdown grace for Python calls and its log are dropped; a Python thread cannot be stopped and ends with the process (REQ-SCR-0007). Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the record was briefly deprecated and is restored for Monty only, on the stricter reading of the final scope pass at f483cbf. Only `MontyRunner` has a shutdown API; `PythonRunner` has none, and Python shutdown stays dropped by the owner's recut 3. Version 0.8.0 (decision D87) names the code of a cancelled in-flight Monty call: it is the monty_invoke code `INVOKE.CANCELLED`, so one Monty condition has one code.

### Success Criteria

**Acceptance Criteria:**

- [ ] A deterministic test, with no sleeps, starts a Monty call held at a host function, awaits `MontyRunner::shutdown`, and observes that the Monty call has stopped when shutdown returns and that its error code is `INVOKE.CANCELLED`.
- [ ] A test makes a Monty call after `MontyRunner::shutdown` returns and asserts `ScriptError::of` on the returned `sc_error::Error` is `Some(ScriptError::ShutDown)`.

## REQ-SCR-0015: Scripts read the application's live data through named objects and host functions

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST pass the app objects the application supplies to each Python script call as `objects`.
- A Monty script MUST be able to call by its name a host function the application registered.
- A Python script call MUST read the current state of an app object, including changes the application made after supplying it.

### Rationale

Amended 2026-12-24 (owner, embedded Python): owner ruling 7 (Rand, 2026-12-24): app data available to scripts is a core use case, with the same model for both engines. For Python, the application registers a named Rust object wrapped as a pyo3 class once at startup (`python_object(name, obj)`); each Python call can receive it by name and reads the live object, with no copy. The object must be `Send + Sync` because Python calls run on several pool threads at once (REQ-SCR-0007). For Monty, the application registers named host functions (`host_fn(name, f)`) on the runtime builder; a Monty script calls them, and they read the live data on the Rust side and return a value. Both engines keep Monty-Python parity of capability (ANC-020). Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): app objects reach a Python script as the `objects` argument of `handle(input, conn, objects)` (REQ-SCR-0016); the runtime builder, its `python_object` registration and the mutating flag are dropped. An app object is still `Send + Sync`, because Python calls run on several pool threads at once.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test supplies an app object `app`, calls a Python script endpoint, and observes the script read a field of `app` from `objects`.
- [ ] A test changes `app` after supplying it and observes the next Python call read the changed value.
- [ ] A test registers a host function `count` and observes a Monty script call `count` and receive its return value.

## REQ-SCR-0016: A Python script function gets its input, a database connection and the app objects

**Status:** Proposed
**Version:** 0.7.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-script MUST call the Python script function as `handle(input, conn, objects)`.
- For a script call of a `read-only` script endpoint, `conn` MUST be the read-only connection the application supplied.
- For a script call of a `read-write` script endpoint, `conn` MUST be the read-write connection the application supplied.

### Rationale

Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."), ruling 1: `input` is the call's JSON input, `conn` is a plain database connection on which the script runs raw SQL freely, including its own transactions, and `objects` are the app objects (REQ-SCR-0015). There is no `ctx`, no `Reader` or `Editor` wrapper, no store lookup by name, no batch transaction API, no handle-lifetime rule and no access check in sc-script. Ruling 2: read-only means the connection itself is read-only ; there is no parsing and no guard. Python scripts are trusted code (REQ-SCR-0007). Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): read-only and read-write behaviour is tested on the template's SQLite fixture; on Postgres and MySQL read-only comes from a database role the application configures, which the template documents and does not test. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24, reversible, to be reported to Rand) under the owner's principle (Rand, 2026-12-24: "you simply get a read-only db-connection or a read-write db-connection. Done" and "you don't need to write wrappers for everything"): `conn` is a real driver connection the application opens itself in Python; sc-script and the template add no Rust bridge or wrapper. On SQLite the template opens stdlib `sqlite3.connect("file:<db>?mode=ro", uri=True)` for `read-only` endpoints and a normal connection with WAL and `busy_timeout` for `read-write` endpoints, so `BEGIN`, `UPDATE` and `COMMIT` work natively. On Postgres and MySQL the application passes a driver connection, such as psycopg or PyMySQL, opened with a read-only role URL; this is documented and build-only. Script code is never rerun: the transaction reruns of REQ-STO-0112 apply only to Rust closures. Amended 2026-12-24 (architect ruling, pyr, plan critical review s5-c5): the application supplies the connection through an optional Python callable `connect(access, timeout) -> conn` given to `PythonRunner` by the generated `service` crate; the runner calls it on the pool thread at call start with the access mode and the call timeout in seconds and calls `conn.close()` after `handle` returns, and with no `connect`, `conn` is `None` (ADR-RUN-0034 point 7).

Amended 2026-12-24 in phase-l (architect ruling pyr, plan task run-phase-l.66): the generated template wires only the read-only SQLite connection (ADR-RUN-0034 point 17), so its fixture proves only the read-only criterion; the read-write criterion is proven in sc-script's own tests with a test-supplied `connect` returning a temporary-file `sqlite3` connection. A read-write connection, opened with `timeout=<timeout>` as its busy timeout, is a documented application choice, not template behaviour.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python script endpoint's `handle(input, conn, objects)` receives the JSON input, a connection and the app objects.
- [ ] On the template's SQLite fixture, a `read-only` endpoint's script runs a `SELECT` on `conn` successfully, and then an `UPDATE` on the same `conn` fails with SQLite's error "attempt to write a readonly database".
- [ ] In sc-script's own tests, with a test-supplied `connect` that returns a `sqlite3` connection to a temporary file, a `read-write` endpoint's script runs `BEGIN`, an `UPDATE` and `COMMIT` on `conn`, and the change is stored.
- [ ] The template's documentation tells the application to open the read-only Postgres or MySQL driver connection with a URL whose role holds only read privileges.

## REQ-SCR-0017: App data registered for scripts carries a mutating flag and a unique name

**Status:** Deprecated
**Version:** 0.2.0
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

Deprecated 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the mutating flag and the runtime builder's name checks are dropped; the application decides what objects and host functions a script gets. The statements below are kept for history and are not phase-l obligations.

Amended 2026-12-24 (architect, pyr, plan critical review run-phase-l-ph-s4-c3): the access mode of an endpoint (REQ-SCR-0011) must also cover the app data scripts can reach (REQ-SCR-0015), or a `read-only` call could change app state through a registered object or host function. The application marks each one as mutating when it registers it; a `read-only` call never sees a mutating Python object and gets `AccessDenied` from a mutating Monty host function. A name used twice, or one that collides with a name sc-script reserves, would make which object a script receives ambiguous, so it is refused when the runtime is built rather than at call time (ADR-RUN-0034 point 8).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python script call of a `read-only` endpoint finds a mutating app object absent from `ctx.objects` and a non-mutating one present; a `read-write` endpoint's call finds both.
- [ ] A Monty script call of a `read-only` endpoint calling a mutating app host function receives `AccessDenied`; a non-mutating one returns its value.
- [ ] Registering two app objects with the same name, or one with a reserved name, makes the runtime build return `InvalidArgument`.

## REQ-SCR-0018: Python script endpoints need CPython 3.14 or later

**Status:** Deprecated
**Version:** 0.3.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- Building the application binary with `script_endpoints` true MUST fail against a CPython older than 3.14.

### Rationale

Deprecated 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): a CPython version floor is a restriction, and pyo3 enforces its own floors. The statements below are kept for history and are not phase-l obligations.

sc-script supports CPython 3.14 and later in both the standard and the free-threaded (3.14t) build (REQ-SCR-0008), and CI runs the Python engine tests on both. Amended 2026-12-24 by the owner's recut 3 (Rand: "you simply get a read-only db-connection or a read-write db-connection. Done. the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the GIL startup log and the refusal of host calls after cancel are dropped; a Python script has no host calls, only its connection and app objects (REQ-SCR-0016).

### Success Criteria

**Acceptance Criteria:**

- [ ] Building a generated project with `script_endpoints` true against CPython 3.13 fails; against 3.14 and 3.14t it succeeds.

## REQ-SCR-0019: Script failures reach the caller as sc-error codes

**Status:** Active
**Version:** 1.3.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, D14): sc-script returns an
`sc_error::Error`, and sc-error-py builds the Python `ScError` from that error
([REQ-SEP-0002](../sc-error-py/requirements.md)). `ScriptError` is the enum
that sc-script declares with `sc_error::error_codes!`; each variant is a
`SCRIPT.*` code row with its class, and the script code is the row of the
`Script` variant.

Amended 2026-12-27 (decision D87): a failed Monty call, including one ended by
the Monty runner's own timeout or cancel, carries a monty_invoke code from the
`InvokeError` variants (`INVOKE.TIMED_OUT`, `INVOKE.CANCELLED` for the runner's
own paths); `SCRIPT.TIMEOUT` and `SCRIPT.CANCELLED` are Python-runner codes only.
The table gains `SCRIPT.CANCELLED`, `SCRIPT.SOURCE` and `SCRIPT.INVALID_INPUT`,
and `SCRIPT.FAILED` covers all of the script's own failures. `IO` and `ARGUMENT`
are sc-error's standard classes, redeclared by `ScriptError`.

| `ScriptError` variant | Code | Class | Used when | Hint |
|---|---|---|---|---|
| `Script` | `SCRIPT.FAILED` | `INTERNAL` | a Python script function raised an exception, returned output that is not JSON, or its source holds a NUL byte, or a script thread could not be spawned | |
| `ShutDown` | `SCRIPT.SHUT_DOWN` | `UNAVAILABLE` | a Monty call was made after `MontyRunner::shutdown` returned ([REQ-SCR-0014](#req-scr-0014-montyrunnershutdown-stops-monty-calls-and-refuses-later-calls)) | |
| `Busy` | `SCRIPT.BUSY` | `UNAVAILABLE` | every thread of the Python thread pool was busy ([REQ-SCR-0007](#req-scr-0007-python-script-endpoints-run-embedded-in-the-daemon-on-one-python-thread-pool)) | |
| `Timeout` | `SCRIPT.TIMEOUT` | `UNAVAILABLE` | a Python script call passed its call timeout ([REQ-SCR-0007](#req-scr-0007-python-script-endpoints-run-embedded-in-the-daemon-on-one-python-thread-pool)) | |
| `Cancelled` | `SCRIPT.CANCELLED` | `UNAVAILABLE` | a Python script call was cancelled | Run the script again if still needed. |
| `Source { path, message }` | `SCRIPT.SOURCE` | `IO` | the script file cannot be loaded, by either runner | Check the script path and permissions. |
| `InvalidInput` | `SCRIPT.INVALID_INPUT` | `ARGUMENT` | the call input is not a JSON object, the endpoint is of the wrong kind, or the thread count is over the limit | |

**MUST statements:**

- When a Python script function raises an exception, sc-script MUST return an `sc_error::Error` whose `ScriptError::of` value is `Script`.
- The message of that `sc_error::Error` MUST be the text of the exception.
- When a Monty script call fails, the error sc-script returns MUST carry a monty_invoke code.
- Each `ScriptError` variant in the table above MUST have the code and class of its row.

### Rationale

Script failures, Python exceptions and Monty errors, become sc-error codes (phase-m ANC-006). Decision D14 states the two rules: Monty errors are sc-invoke codes, and a Python exception becomes an sc-error-py `ScError` with the script code and the exception text as its message. A caller then branches on one code set for every script endpoint, whatever its script kind. Version 1.2.0 adds the `ScriptError` code table (decisions D13 and D32): the script code is `SCRIPT.FAILED`, and a refused call (shut down, saturated pool or passed call timeout) is class `UNAVAILABLE` because the caller can retry it later. A Monty script exception is `InvokeError::Panicked` by REQ-MINV-0001 ("If the script raises an exception, `MontyInvoker` MUST return `Panicked`"), and its code is an sc-invoke code by REQ-MINV-0008. Version 1.3.0 (decision D87): the Monty runner's own timeout and cancel paths also return monty_invoke codes, so one Monty condition has one code; caller and configuration errors get their own `ARGUMENT` code, `SCRIPT.INVALID_INPUT`, apart from the script's own failures in `SCRIPT.FAILED`; a script file that cannot be loaded is an `IO` failure.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls a Python script endpoint whose function runs `raise ValueError("bad input")` and asserts `ScriptError::of` on the returned `sc_error::Error` is `Some(ScriptError::Script)` and its message is `bad input`.
- [ ] A test calls a Monty script endpoint whose script runs `raise ValueError("x")` and asserts the returned error's code is the code of `InvokeError::Panicked` (REQ-MINV-0001, REQ-MINV-0008).
- [ ] A test lets a Monty call pass the Monty runner's own call timeout and asserts its code is `INVOKE.TIMED_OUT`, not `SCRIPT.TIMEOUT`.
- [ ] A test asserts, for each row of the `ScriptError` table, that the `sc_error::Error` made from that variant has the row's code and class.
