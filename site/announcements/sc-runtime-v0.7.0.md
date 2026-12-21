# sc-runtime v0.7.0 — One UI for Browser, Desktop, and MCP Apps

**Status:** Upcoming · **Planned tag:** `v0.7.0` · **Previous:** `v0.6.0`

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

The Rust SDK crates and `sc-runtime-ui` use `0.7.0`. The npm package ships with
the release, with no interim package or prerelease. Publication and registry
consumer verification are still pending; this announcement does not record a
completed release.

See the [release preparation and upgrade notes](https://github.com/randlee/sc-runtime/blob/develop/docs/releases/0.7.0.md)
and the [changelog](https://github.com/randlee/sc-runtime/blob/develop/CHANGELOG.md) for the release scope and verification
handoff. Existing generated applications can continue without a presentation;
new presentation dependencies are selected explicitly.
