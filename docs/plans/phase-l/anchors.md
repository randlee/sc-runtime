# Anchors - phase-l

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-l/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | locked |  | 2026-12-23 |
| ANC-002 | locked |  | 2026-12-23 |
| ANC-003 | locked |  | 2026-12-23 |
| ANC-004 | locked |  | 2026-12-23 |
| ANC-005 | locked |  | 2026-12-23 |
| ANC-006 | locked |  | 2026-12-23 |
| ANC-007 | locked |  | 2026-12-23 |
| ANC-008 | retired |  | 2026-12-23 |
| ANC-009 | retired |  | 2026-12-23 |
| ANC-010 | retired |  | 2026-12-23 |
| ANC-011 | locked |  | 2026-12-23 |
| ANC-012 | locked |  | 2026-12-23 |
| ANC-013 | retired |  | 2026-12-23 |
| ANC-014 | retired |  | 2026-12-23 |
| ANC-015 | retired |  | 2026-12-23 |
| ANC-016 | locked |  | 2026-12-23 |
| ANC-017 | locked |  | 2026-12-23 |
| ANC-018 | locked |  | 2026-12-23 |
| ANC-019 | locked |  | 2026-12-23 |
| ANC-020 | locked |  | 2026-12-23 |
| ANC-021 | retired |  | 2026-12-23 |
| ANC-022 | locked |  | 2026-12-23 |
| ANC-023 | locked |  | 2026-12-25 |
| ANC-024 | locked |  | 2026-12-25 |
| ANC-025 | locked |  | 2026-12-25 |
| ANC-026 | locked |  | 2026-12-25 |
| ANC-027 | locked |  | 2026-12-25 |

## ANC-001

Anchor: Phase-l makes sc-runtime a framework for rapidly developing integrated Monty, Python and Rust apps: a consumer can serve an endpoint implemented in a Monty or Python script.

> one of the goals of sc-runtime it rapid development of python-rust apps.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-002

Anchor: Script endpoints support both Python and Monty.

> python and monty

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-003

Anchor: Script endpoints are registered with a typed Rust shim (one line per endpoint, Req/Resp Rust types) in phase-l; a config-only declaration file is a later phase.

> Typed shim, then config (Recommended)

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-004

Anchor: A script endpoint can do CRUD on one or more of the app's databases and can read config values.

> the most basic would do crud operations w/ one or more databases.  the endpoint may also need access to config variables.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-005

Anchor: Every script endpoint gets logging injected by the daemon; OpenTelemetry propagates into script endpoints once sc-observability supports it.

> we definantly want logging injected and otel when sc-observability is improved.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-006

Anchor: Easy test support for script endpoints is part of the MVP.

> and setting up easy test support is a mvp goal.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-007

Anchor: A consumer can prototype an endpoint in Python or Monty and later rewrite it in Rust with the same contract and tests, choosing what to port from tests, requirements and performance.

> what I expect the pattern to be is consumers quickly prototype what they need in python or monty.  based on testing/requirements/performance, they will then rewrite the performance critical methods in rust.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-008

Anchor: Python endpoints can run either as a process per call or on a worker pool; Python is never embedded in the daemon process.

> option for both process per call, worker pool.  embedded in the daemon seems to be worst performance and most dangerous unless I am missing something.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-009

Anchor: The Python environment is under the consumer's control, with uv as the default.

> environment should be under the consumers control w/ default fast (uv?).

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-010

Anchor: Phase-l delivers both a scaffolded Python helper and a consumer-built wheel that lets Python call the consumer's Rust code, unless the wheel proves to need a lot of additional work.

> we can do both in mvp if it doesn't take a lot of additional work

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-011

Anchor: Scripts can run custom queries through the same storage pipeline as the typed storage calls.

> we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-012

Anchor: A script selects a database by its configured store name.

> 6. yes (multiple databases: a script picks a store by its configured name)

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-013

Anchor: Each script endpoint declares config access as none, read-only or read-write.

> should have option of read-only or read-write access

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-014

Anchor: Script endpoints support hot reload.

> why no hot relead? Is that difficult? ... 8. yes

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-015

Anchor: Each endpoint's concurrent-call limit is adjustable by the consumer.

> as long as we can adjust the value this is fine

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-016

Anchor: The template's answers gain script_endpoints (default true), generating Python and Monty example endpoints with tests.

> 10. yes

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-017

Anchor: The script-endpoint crate is named sc-script; Monty execution stays in monty-invoke.

> sc-script or sc-python?  would monty scripting be added to monty-invoke? ... 11. yes

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-018

Anchor: Monty is a first-class citizen and the preferred script kind for end users, with solid Monty examples.

> We will want to use monty for end user as much as possible due to performance and memory and startup times.  make sure it is a first class citizen and we have solid monty examples.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-019

Anchor: The template ships a Monty endpoint example and a Python endpoint example that each log through sc-observability, reusing the existing Monty support in atm and sc-compose.

> we already have atm and sc-compose support for monty.  make sure we have a logging example w/ sc-observability using monty.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-020

Anchor: Every script-endpoint capability, example and test aid is delivered for both Monty and Python; the only differences allowed are Python's process model and environment (ANC-008, ANC-009), which Monty does not need.

> Keep Monty-Python parity in anchors

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-021

Anchor: Each script endpoint is marked read-only or read-write; the host enforces the mark on store and config access for Monty and Python alike, Python worker pools are separated by mark, and the mark is exposed on CLI, HTTP and MCP so a later session layer can enforce reader and editor roles.

> can you set up the concept of 'read-only' workers/calls? I a thinking about setting up read-only and read-write sessions at the http/mcp layer and authentication.  I.e. as a general feature users could log-in as reader or editor. Identifying workers as read-only/read-write would make enforcement much easier.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: retired. Version 2.

## ANC-022

Anchor: Reader and editor login, sessions and authentication on HTTP and MCP are a later phase, not phase-l.

> Auth is later phase.

Said by Rand, Rand to pyr@run, phase-l intake discussion, 2026-12-23. Status: locked. Version 1.

## ANC-023

Anchor: Python endpoints run embedded in the daemon process through pyo3, on one pool of blocking threads whose size the application sets; a call made when every thread is busy fails at once. Python scripts are trusted code like the app's Rust code; untrusted scripts use Monty. In the generated template, embedded Python is an opt-in python feature, off by default.

> lock

Said by Rand, Rand to pyr@run 2026-12-25: 'lock' on the run-yjmg draft; owner rulings 2026-12-24 recorded in ADR-RUN-0034, 2026-12-25. Status: locked. Version 1.

## ANC-024

Anchor: Python uses the interpreter the daemon is built against; sc-script sets no version floor and requires no uv, maturin or wheel. The template CI tests on free-threaded CPython 3.14t.

> lock

Said by Rand, Rand to pyr@run 2026-12-25: 'lock' on the run-yjmg draft; owner rulings 2026-12-24 recorded in ADR-RUN-0034, 2026-12-25. Status: locked. Version 1.

## ANC-025

Anchor: Phase-l delivers a scaffolded Python example endpoint with pytest tests; there is no consumer-built wheel, because embedded Python reaches the app's objects directly.

> lock

Said by Rand, Rand to pyr@run 2026-12-25: 'lock' on the run-yjmg draft; owner rulings 2026-12-24 recorded in ADR-RUN-0034, 2026-12-25. Status: locked. Version 1.

## ANC-026

Anchor: The application sets the size of the one Python thread pool shared by all Python endpoints; there are no per-endpoint concurrency caps.

> lock

Said by Rand, Rand to pyr@run 2026-12-25: 'lock' on the run-yjmg draft; owner rulings 2026-12-24 recorded in ADR-RUN-0034, 2026-12-25. Status: locked. Version 1.

## ANC-027

Anchor: A read-only endpoint gets a read-only connection from the application, and the database server refuses writes; sc-script parses no SQL and makes no access checks.

> lock

Said by Rand, Rand to pyr@run 2026-12-25: 'lock' on the run-yjmg draft; owner rulings 2026-12-24 recorded in ADR-RUN-0034, 2026-12-25. Status: locked. Version 1.
