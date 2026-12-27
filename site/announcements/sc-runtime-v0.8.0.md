# sc-runtime v0.8.0 — Endpoints That Are Just a Script

**Released:** December 26, 2026 · **Tag:** `v0.8.0` · **Previous:** `v0.7.2` (December 24, 2026)

**Install:**
`cargo add sc-runtime@0.8.0` (the whole SDK publishes in lockstep at 0.8.0) ·
`pip install --upgrade sc-config-py` (Python ≥3.11, PyPI at 0.8.0) ·
`npm install @synaptic-canvas/runtime-ui@0.8.0` ·
`cargo generate --path template` from the tag, or the [GitHub release](https://github.com/randlee/sc-runtime/releases/tag/v0.8.0) artifacts

[README](https://github.com/randlee/sc-runtime/blob/main/README.md) · [CHANGELOG](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md) · [Release v0.8.0](https://github.com/randlee/sc-runtime/releases/tag/v0.8.0)

> 0.8.0 adds one new crate and one new idea: an endpoint whose body is a script. `sc-script`
> registers a script as a typed operation with a single Rust line per endpoint, and the same
> endpoint is then reachable on the CLI, over HTTP and through MCP — no per-transport handler, no
> bespoke glue. A Monty script calls host functions your application registers; a Python script
> receives a database connection and your application's own objects. Monty is preferred and
> enabled by default, needs no libpython, and a generated app opts into embedded Python
> explicitly.

---

## Rust Product Developer

**As a Rust product developer, I want to serve a script as a typed operation on every transport from one declaration, so that adding a behaviour to my tool is a script file and a line of wiring, not a handler per front end.**

`ScriptEndpoint::new(name, Script::Monty(path))` is the whole declaration: an operation name, a
script source, and — by default — `AccessMode::ReadOnly` and `DEFAULT_TIMEOUT`. Register it and the
endpoint answers on the CLI, on HTTP and on MCP with one typed operation registration behind it, so
the CLI and the wire share the operation name, schema and input errors. A generated app ships two
of them as examples, `scripts/monty_example.mty` and `scripts/python_example.py`, each callable as
`<project> script monty_example --name Ada` from the CLI.

The Monty path is the one your application drives. Host functions are registered on the
`MontyInvoker` before it reaches the runner — each takes one JSON value and returns one JSON value,
async host functions are awaited in place and may read the application's live shared data, and the
runner deliberately adds no host functions and no access checks of its own. The source file is read
on every call; its last expression is the JSON response and `input` is the request JSON. The
endpoint timeout becomes the Monty job's duration limit, including host-call awaits; host functions
receive the deadline and the cancellation token in their context, cancelling ends the call, and
`runner.shutdown()` cancels in-flight calls, waits for them to stop and refuses later calls with
`ScriptError::ShutDown`.

The Python path is opt-in and gives a script more of the application. With the `python` feature on
`sc-script`, `PythonRunner` calls the script's `handle(input, conn, objects)`; the application
supplies an optional `connect(access, timeout)` callable that opens the driver connection on the
Python pool thread, and the runner closes it after the call — with no callable, `conn` is `None`.
`objects` holds your named application objects, so a script logs through your logger rather than its
own. Python runs embedded in the daemon through pyo3 on a thread pool you size, and Python scripts
are trusted application code: a timed-out or cancelled Python call can keep running on its pool
thread. Script paths resolve from the configuration root rather than the process working directory,
and a deployed application stages its script assets, so the layout that works in a checkout works
after install.

Benchmarks recorded at `benchmark-v0.8.0` back the claims rather than decorating them: the hook
harness passes 8 of 8 cases within its ceilings, and SQLite writes measure 161,751 row writes per
second with 24,912 in the transactional path.

## Template / CI Integrator

**As a team lead starting a new SC tool, I want a generated project whose optional parts are actually optional, so that the default build is the smallest thing that works and CI proves the bigger one still does.**

The generator gained a `script_endpoints` question (default yes). Answering no removes the Monty
and Python example scripts, their tooling and their per-crate wiring; answering yes gives you two
working endpoints across CLI, HTTP and MCP as the pattern to copy. The important change is what the
default build contains: `sc-script` no longer arrives with its `python` feature enabled in the
template, so a default generated project keeps Monty endpoints without linking libpython. Embedded
Python is now an explicit `cargo build --workspace --features python` on the daemon and CLI, and
that daemon then needs the matching libpython runtime where it is deployed. The template README
spells out the CPython 3.14t requirement, and names `cargo run -p <project>-daemon --features
python --example api_bless` as the way to refresh API snapshots when you turn the feature on after
the initial setup.

Generated CI exercises the feature rather than assuming it: embedded Python gets its own build and
test lane, alongside the existing SQLite, desktop, browser and MCP App fixture. Pyright in strict
mode and pytest still check the Python source in default builds, so the scripts are linted even
when the interpreter is not linked.

Two toolchain facts to carry into the pipeline: runtime tooling now requires **sc-compose 1.10.1**,
and the template's dependency versions, the Python binding and `@synaptic-canvas/runtime-ui` all
advance to 0.8.0 in lockstep with the Rust crates. Generated libraries keep the `<project>_<role>`
naming introduced in 0.7.2, so a project generated before that needs the rename migration from the
[0.7.x bug-fix notes](https://github.com/randlee/sc-runtime/blob/main/site/announcements/sc-runtime-v0.7.0.md).

## Plugin Author (module/transport consumer)

**As a plugin author, I want the script and invocation contracts as separate crates, so that I can register host functions or drive a script without adopting the whole runtime.**

The two new pieces are leaves, not a framework. `sc-script` declares an endpoint's source, access
metadata and call timeout, and consumes `sc-command` for `OpName` and `AccessMode`; `monty-invoke`
carries the Monty invocation surface, now exporting its job-timeout bounds so a caller can reason
about the limit instead of hard-coding one, with `invoke_value` and a single tokio clock behind it.
Host functions are shared through that invocation layer — the generated template and `sc-script`
register the same way — and `sc-script`'s `python` feature is a feature on that one crate, so
linking pyo3 is a decision your manifest makes rather than one the runtime makes for you.

## Observability Consumer

**Skipped for this release.** No NEW logging or telemetry surface lands in 0.8.0: the runtime still
carries `sc-observability-types` for the shared error-code vocabulary, and the optional
`sc-observability-otel` path remains an open commitment rather than a shipped feature. The
`python` feature is the only new build dimension, and it changes what runs a script, not what the
runtime logs.

---

## Version and availability

Every SDK crate publishes at 0.8.0 in lockstep — `sc-runtime`, `sc-command`, `sc-config`,
`sc-storage`, `sc-transport`, `sc-script`, `sc-invoke`, `monty-invoke`, `sc-cron`,
`sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-runtime-desktop`. The Python binding is
`sc-config-py` 0.8.0 on PyPI, the UI client is `@synaptic-canvas/runtime-ui` 0.8.0 on npm, and the
GitHub release carries the artifacts. The publish kit is pinned to `sc-publish` `d9f9272`, which is
where the sc-compose 1.10.1 floor comes from.

### Since v0.7.0

0.7.1 and 0.7.2 shipped as bug-fix cuts and are documented as notes on the
[v0.7.0 announcement](https://github.com/randlee/sc-runtime/blob/main/site/announcements/sc-runtime-v0.7.0.md).
Two of their changes remain relevant if you are moving from 0.7.0 rather than 0.7.2: the npm client
publishes as the scoped `@synaptic-canvas/runtime-ui` (0.7.0 did not publish it at all), and
generated libraries are named `<project>_<role>` with packages as `<project>-<role>` — set each
crate's `[lib] name`, move `widgets.db` to `<project>.db` or keep the explicit path, and rename the
UI package to `<project>-ui`.

> Personas with no work in this release are named rather than omitted: the Observability Consumer
> gains no logging or telemetry change, and the Fleet operator / SRE still has no deployment
> surface here — daemon supervision and collector rollout remain sc-observability's and scterm's
> story. The release is carried by the Rust Product Developer and Template / CI Integrator
> sections, with the Plugin Author gaining the leaf contracts that make both work.
