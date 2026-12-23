# sc-runtime v0.7.0 — One UI for Browser, Desktop, and MCP Apps

**Released:** December 22, 2026 · **Superseded by `v0.7.1`** — pin 0.7.1, not 0.7.0 (see [the v0.7.1 note](#v071--bug-fix-patch-this-is-the-version-to-pin)) · **Previous:** `v0.6.0`

> **v0.7.0 shipped with a packaging defect.** The `sc-runtime-ui` npm package was not published from this tag, and generated projects declared a dependency on the unscoped name `sc-runtime-ui@0.7.0`, which does not exist in the npm registry. A benchmark version collision in generated Cargo locks and a teardown check that missed surviving descendants came with it. `v0.7.1`, released the next day, is the same feature scope with those repaired at the source; take the version from 0.7.1.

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

The Rust SDK crates use `0.7.0`; the UI package ships as `sc-runtime-ui` at `0.7.0`. That publication did not complete — see the v0.7.1 note below for the corrected name and the live channel state.

See the [release preparation and upgrade notes](https://github.com/randlee/sc-runtime/blob/develop/docs/releases/0.7.0.md)
and the [changelog](https://github.com/randlee/sc-runtime/blob/develop/CHANGELOG.md) for the release scope and verification
handoff. Existing generated applications can continue without a presentation;
new presentation dependencies are selected explicitly.

---

## v0.7.1 — bug-fix patch (this is the version to pin)

**As a team lead generating a new SC tool, I want the generated project's dependencies to resolve on the first `npm install` and the first `cargo build`, so that "new repo" does not start with a broken lockfile.**

The npm client is now published under a scope that exists: `@synaptic-canvas/runtime-ui`, with public access. Generated UI imports, local checkout dependencies and the registry consumer checks all use the scoped name, and the source directory stays `packages/sc-runtime-ui`, so nothing in your tree moves — only the dependency specifier does. The release tarball `synaptic-canvas-runtime-ui-0.7.1.tgz` is attached to the v0.7.1 release. One honest caveat at time of writing: `https://registry.npmjs.org/@synaptic-canvas/runtime-ui` still returns 404, so the scoped package's registry publication has not been served yet — install from the release tarball until it is.

The benchmark version collision is fixed. Generated Cargo locks could resolve two different benchmark versions of the same crate, which surfaced as a lockfile that would not build from a clean checkout; `tests/unit/ci/test_benchmark_tag.py` now pins that behaviour, and a new version-sync test asserts the SDK, Python binding and template dependency versions move together — so a future release cannot bump one and strand the others. The generation smoke driver's teardown control now detects surviving descendant processes, which stopped orphaned generator children from making a passing smoke run look like a leak.

**As a Rust product developer, I want the version bump and the crates to move together, so that pinning the SDK gives me one coherent release.**

The Rust SDK crates, the Python binding (`sc_config_py`) and the generated-template runtime dependency all advance to `0.7.1`. Available now: crates.io (`sc-runtime` 0.7.1), PyPI (`sc_config_py` 0.7.1), and the [GitHub release](https://github.com/randlee/sc-runtime/releases/tag/v0.7.1) with all six `cp311-abi3` wheel platforms, the sdist, the checksums and the UI tarball. No API or behaviour change from 0.7.0 beyond these fixes — the 0.7.0 feature scope above is what you get.

See the [changelog](https://github.com/randlee/sc-runtime/blob/develop/CHANGELOG.md) for the exact fix list.

