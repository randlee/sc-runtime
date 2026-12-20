# j-0b scratch prototype

Never merge this branch. The feature-branch deliverable is
`docs/plans/phase-j/spikes/j-0b.md`.

Generated from `wizard/fixtures/sqlite-mcp.json` at b2ce74d using the repository's
`new_project.cargo_generate`, `apply_checkout_patch` and `render_documents`
functions. The full generator recipes were deliberately not run: this is the
spike build, not a qualification of every generated-project recipe.

From this directory:

```sh
npm ci
npm run build
cargo build --locked -p widget-app-daemon --bins
npm run bundle
npm test
```

The generated workspace contains absolute checkout patches pointing at the
original scratch worktree. Keep it at that location for the manual check.
`package.mjs` produces `artifacts/j-0b-remote.mcpb` and
`artifacts/j-0b-stdio.mcpb`, both with manifest version 0.3. The native binary
is for macOS arm64. The remote archive bundles mcp-remote 0.19.0 and its
production dependencies; it does not download them when installed.

For the remote variant, first run the generated HTTP daemon with an explicit
port you have chosen, and put that port into the extension's configuration:

```sh
WIDGET_APP__INSTANCE_ROOT=/tmp/sc-runtime-j0b-manual \
  target/debug/widget-app-daemon --endpoint tcp:127.0.0.1:3000
```

For the native variant no HTTP daemon is needed. It runs
`server/widget-app-stdio`, using rmcp `transport-io` and the same `WidgetServer`
and service implementation as HTTP. Its default database is
`$TMPDIR/sc-runtime-j0b-stdio.db` (Rust's platform temp directory).

Install each archive via Claude Desktop's extension settings. In a fresh chat,
create a widget, then request that widget by its returned id. The get tool
advertises `ui://widget/view.html`. Use the displayed form to create another
widget. The page displays the whole tool result and whether structuredContent
arrived. Record actual host behavior and Desktop build on run-phase-j.11.

`J0B_OMIT_LISTING=1` and `J0B_OMIT_CAPABILITY=1` are scratch-only ablation knobs
(set them in the spawned server's environment, or on the HTTP daemon).
Omitting the listing currently means returning an empty resource list. It
is not the same as making resources/list return Method Not Found.

`probe.test.mjs` uses real binaries, actual unpacked .mcpb entrypoints and
real SQLite stores. Its ext-apps AppBridge is a **controlled test host** on
linked SDK in-memory transports. It proves protocol/data round trips; it
does not run the HTML in a browser or prove Claude Desktop renders it.
Readiness and protocol events drive the probes; their 120-second limits are
failure-only guards, not timing assertions.

The 1 MB View and largest-list host measurements belong to run-phase-j.11.
This prototype's default HTML is 216,860 bytes; that is not a host size limit.
