# sc-runtime v0.7.0 — One UI for Browser, Desktop, and MCP Apps

**Status:** Released December 22, 2026 — patched by `v0.7.1` and `v0.7.2` (see bug-fix notes) · **Tag:** `v0.7.0` · **Previous:** `v0.6.0`

sc-runtime 0.7.0 adds three optional presentations to generated applications:
a browser UI, a Tauri desktop shell, and an MCP App View. They share the same
Vue screens and operation envelopes. The adapter changes with the presentation;
the screen calls the same `AppClient` port.

## What is included

- **`sc-runtime-ui`**, a new npm package with HTTP, Tauri, and MCP clients and a
  fake client for deterministic screen tests.
- **`sc-runtime-desktop`**, a new Rust crate providing the Tauri operation bridge
  and daemon lifecycle integration.
- **Optional generated presentations.** Select `ui = web` or `web-desktop`, and
  enable `mcp_app` for a standalone View. Unselected presentations contribute no
  presentation files or dependencies.
- **One typed operation registration** for HTTP and MCP, with generated API
  schemas and TypeScript types.

The combined SQLite fixture exercises all three presentations. Its CI runs the
generated consumer recipes, browser and View smoke tests, and native desktop
smoke test. Each presentation creates a widget through its adapter and displays
the result.

## Version and availability

The Rust SDK crates and `sc-runtime-ui` use `0.7.0`. The Rust crates, Python
binding and GitHub release artifacts published on December 22, 2026. The npm
client did **not** publish at 0.7.0; it publishes as
`@synaptic-canvas/runtime-ui` from v0.7.1 (see below).

See the [release preparation and upgrade notes](https://github.com/randlee/sc-runtime/blob/develop/docs/releases/0.7.0.md)
and the [changelog](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md) for the release scope and verification
handoff. Existing generated applications can continue without a presentation;
new presentation dependencies are selected explicitly.

---

## Bug-fix notes — v0.7.1 and v0.7.2 (December 23–24, 2026)

**v0.7.0 shipped without its npm client: generated browser, desktop and MCP App
presentations could not install `sc-runtime-ui`. Use v0.7.2.**

### Template / CI Integrator

**As a team lead starting a new SC tool, I want the generated presentation packages to install from a published artifact, so that a new scaffold does not depend on a developer's local checkout to build.**

v0.7.1 publishes the npm client as `@synaptic-canvas/runtime-ui` with public
access. Generated UI imports, local checkout dependencies and registry consumer
checks use the scoped package name; the source directory stays
`packages/sc-runtime-ui`. v0.7.2 restores the pinned publish kit and matching
npm archive configuration and installs `runtime-ui` from the GitHub release
archive, so a generated project resolves the client from a published artifact.

Generated template tests also stop depending on wall-clock time: v0.7.2 moves
them to `hexide-testing` 0.2 from crates.io — no sleeps, real time or polling,
with planted-hang negative controls that prove a test fails when it should. For
anyone maintaining a generated project's CI, runs are deterministic and hang
detection is measured rather than assumed.

### Rust Product Developer

**As a Rust product developer, I want a patch release that changes packaging, not my API, so that upgrading from 0.7.0 does not reopen my integration work.**

v0.7.1 and v0.7.2 are packaging and test-infrastructure patches: no public Rust
API changed, and the 0.7.0 presentation surface (`AppClient`,
`sc-runtime-desktop`, typed operation registration) is identical. The only
Cargo-visible change is the lockstep version bump — the Rust SDK, Python binding
and generated template dependency versions all advance to 0.7.2. Known gap
carried in 0.7.2: the sc-invoke `ProcessInvoker::invoke` entry and monty VM-path
deadline tests remain partial (tracked as run-mpd7).

### Not affected

- **Plugin Author** — `sc-config`, `sc-transport` and `sc-command` contracts are unchanged.
- **Observability Consumer** — the logging and optional OTLP path is unchanged.

See the [v0.7.2 release](https://github.com/randlee/sc-runtime/releases/tag/v0.7.2)
and the [changelog](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md).
