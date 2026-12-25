# Anchors - phase-l

Rendered from `anchors.json`; edit that file, not this one.

## ANC-001 (directive, locked)

Phase-l makes sc-runtime a framework for rapidly developing integrated Monty, Python and Rust apps: a consumer can serve an endpoint implemented in a Monty or Python script.

> one of the goals of sc-runtime it rapid development of python-rust apps.

Rand, 2026-12-23

## ANC-002 (directive, locked)

Script endpoints support both Python and Monty.

> python and monty

Rand, 2026-12-23

## ANC-003 (decision, locked)

Script endpoints are registered with a typed Rust shim (one line per endpoint, Req/Resp Rust types) in phase-l; a config-only declaration file is a later phase.

> Typed shim, then config (Recommended)

Rand, 2026-12-23

## ANC-004 (requirement, locked)

A script endpoint can do CRUD on one or more of the app's databases and can read config values.

> the most basic would do crud operations w/ one or more databases.  the endpoint may also need access to config variables.

Rand, 2026-12-23

## ANC-005 (requirement, locked)

Every script endpoint gets logging injected by the daemon; OpenTelemetry propagates into script endpoints once sc-observability supports it.

> we definantly want logging injected and otel when sc-observability is improved.

Rand, 2026-12-23

## ANC-006 (requirement, locked)

Easy test support for script endpoints is part of the MVP.

> and setting up easy test support is a mvp goal.

Rand, 2026-12-23

## ANC-007 (requirement, locked)

A consumer can prototype an endpoint in Python or Monty and later rewrite it in Rust with the same contract and tests, choosing what to port from tests, requirements and performance.

> what I expect the pattern to be is consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust.

Rand, 2026-12-23

## ANC-008 (decision, retired)

Retired 2026-12-25: replaced by ANC-023.

Python endpoints can run either as a process per call or on a worker pool; Python is never embedded in the daemon process.

> option for both process per call, worker pool.  embedded in the daemon seems to be worst performance and most dangerous unless I am missing something.

Rand, 2026-12-23

## ANC-009 (requirement, retired)

Retired 2026-12-25: replaced by ANC-024.

The Python environment is under the consumer's control, with uv as the default.

> environment should be under the consumers control w/ default fast (uv?).

Rand, 2026-12-23

## ANC-010 (decision, retired)

Retired 2026-12-25: replaced by ANC-025.

Phase-l delivers both a scaffolded Python helper and a consumer-built wheel that lets Python call the consumer's Rust code, unless the wheel proves to need a lot of additional work.

> we can do both in mvp if it doesn't take a lot of additional work

Rand, 2026-12-23

## ANC-011 (requirement, locked)

Scripts can run custom queries through the same storage pipeline as the typed storage calls.

> we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping

Rand, 2026-12-23

## ANC-012 (decision, locked)

A script selects a database by its configured store name.

> 6. yes (multiple databases: a script picks a store by its configured name)

Rand, 2026-12-23

## ANC-013 (requirement, retired)

Retired 2026-12-25: dropped by owner recut 2 (Rand 2026-12-24); retirement locked by Rand 2026-12-25 (run-yjmg).

Each script endpoint declares config access as none, read-only or read-write.

> should have option of read-only or read-write access

Rand, 2026-12-23

## ANC-014 (requirement, retired)

Retired 2026-12-25: dropped by owner recut 2 (Rand 2026-12-24); retirement locked by Rand 2026-12-25 (run-yjmg).

Script endpoints support hot reload.

> why no hot relead? Is that difficult? ... 8. yes

Rand, 2026-12-23

## ANC-015 (requirement, retired)

Retired 2026-12-25: replaced by ANC-026.

Each endpoint's concurrent-call limit is adjustable by the consumer.

> as long as we can adjust the value this is fine

Rand, 2026-12-23

## ANC-016 (decision, locked)

The template's answers gain script_endpoints (default true), generating Python and Monty example endpoints with tests.

> 10. yes

Rand, 2026-12-23

## ANC-017 (decision, locked)

The script-endpoint crate is named sc-script; Monty execution stays in monty-invoke.

> sc-script or sc-python?  would monty scripting be added to monty-invoke? ... 11. yes

Rand, 2026-12-23

## ANC-018 (directive, locked)

Monty is a first-class citizen and the preferred script kind for end users, with solid Monty examples.

> We will want to use monty for end user as much as possible due to performance and memory and startup times.  make sure it is a first class citizen and we have solid monty examples.

Rand, 2026-12-23

## ANC-019 (requirement, locked)

The template ships a Monty endpoint example and a Python endpoint example that each log through sc-observability, reusing the existing Monty support in atm and sc-compose.

> we already have atm and sc-compose support for monty.  make sure we have a logging example w/ sc-observability using monty.

Rand, 2026-12-23

## ANC-020 (directive, locked)

Every script-endpoint capability, example and test aid is delivered for both Monty and Python; the only differences allowed are Python's process model and environment (ANC-008, ANC-009), which Monty does not need.

> Keep Monty-Python parity in anchors

Rand, 2026-12-23

## ANC-021 (requirement, retired)

Retired 2026-12-25: replaced by ANC-027.

Each script endpoint is marked read-only or read-write; the host enforces the mark on store and config access for Monty and Python alike, Python worker pools are separated by mark, and the mark is exposed on CLI, HTTP and MCP so a later session layer can enforce reader and editor roles.

> can you set up the concept of 'read-only' workers/calls? I a thinking about setting up read-only and read-write sessions at the http/mcp layer and authentication.  I.e. as a general feature users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier.

Rand, 2026-12-23

## ANC-022 (decision, locked)

Reader and editor login, sessions and authentication on HTTP and MCP are a later phase, not phase-l.

> Auth is later phase.

Rand, 2026-12-23

## ANC-023 (directive, locked)

Python endpoints run embedded in the daemon process through pyo3, on one pool of blocking threads whose size the application sets; a call made when every thread is busy fails at once. Python scripts are trusted code like the app's Rust code; untrusted scripts use Monty. In the generated template, embedded Python is an opt-in python feature, off by default.

> lock

Rand, 2026-12-25. Replaces ANC-008; owner rulings 2026-12-24 recorded in ADR-RUN-0034 (run-yjmg).

## ANC-024 (directive, locked)

Python uses the interpreter the daemon is built against; sc-script sets no version floor and requires no uv, maturin or wheel. The template CI tests on free-threaded CPython 3.14t.

> lock

Rand, 2026-12-25. Replaces ANC-009; owner rulings 2026-12-24 recorded in ADR-RUN-0034 (run-yjmg).

## ANC-025 (directive, locked)

Phase-l delivers a scaffolded Python example endpoint with pytest tests; there is no consumer-built wheel, because embedded Python reaches the app's objects directly.

> lock

Rand, 2026-12-25. Replaces ANC-010; owner rulings 2026-12-24 recorded in ADR-RUN-0034 (run-yjmg).

## ANC-026 (directive, locked)

The application sets the size of the one Python thread pool shared by all Python endpoints; there are no per-endpoint concurrency caps.

> lock

Rand, 2026-12-25. Replaces ANC-015; owner rulings 2026-12-24 recorded in ADR-RUN-0034 (run-yjmg).

## ANC-027 (directive, locked)

A read-only endpoint gets a read-only connection from the application, and the database server refuses writes; sc-script parses no SQL and makes no access checks.

> lock

Rand, 2026-12-25. Replaces ANC-021; owner rulings 2026-12-24 recorded in ADR-RUN-0034 (run-yjmg).
