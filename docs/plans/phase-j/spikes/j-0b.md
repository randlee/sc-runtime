# j-0b: MCP App View packaged as two Desktop extensions

2026-12-19 · run-phase-j.1.8 · runs@run

Both requested variants build, package and start. Both serve the same embedded
View and carry actual SQLite widget results through the ext-apps API. **Claude
Desktop rendering has not been tested.** All Desktop observations belong to
Rand's non-blocking run-phase-j.11, including discovery requirements,
`structuredContent` forwarding, a 1 MB View and the largest list result.

## Prototype and reproducibility

Prototype source is on **`scratch/phase-j-0b`**, revision
`dbd5ad587bb0e8a8d43826dc109679b857a3a984`, under `j-0b/`. Never merge that
branch. The first scratch commit, `7a61123`, copies the generated `sqlite-mcp`
fixture before modifying it. Generation used the existing
`new_project.cargo_generate`, `apply_checkout_patch` and `render_documents`
functions at base `b2ce74d967ce09612ffa92fb85a46b93437475eb`; the full generator's
setup/lint/test/build recipe chain was not run. No production source is changed
by this spike's deliverable.

Local scratch directory:
`/Users/randlee/github/sc-runtime-worktrees/scratch/phase-j-0b/j-0b`.
The generated Cargo checkout patches refer to that worktree. `SPIKE.md` there
has build and installation instructions. Keep the scratch worktree and the two
archives through run-phase-j.11; remove them after its results are recorded and
the j-8b implementation no longer needs the prototype.

| Input | Tested version |
|---|---|
| rmcp / rmcp-macros | 3.13.0 / 3.13.0 (Cargo.lock) |
| rmcp stdio feature and entrypoint | `transport-io`; `crates/daemon/src/bin/stdio.rs` → `widget-app-stdio` |
| ext-apps | 2.2.0 |
| MCP JavaScript SDK used by the probes | 1.32.3 |
| Vite / vite-plugin-singlefile | 8.4.4 / 2.3.4 |
| mcp-remote | **0.19.0**, bundled with production dependencies and a lockfile |
| mcpb CLI / manifest_version | 2.1.2 / **0.3** |
| Build OS / architecture | macOS 27.2.1 (26B131), arm64 |
| Node | 26.12.1 |
| Installed Claude Desktop version/build | 19.39161.4 / 19.39161.4, read from `/Applications/Claude.app/Contents/Info.plist`; **not exercised** |

## Variant that builds and starts (a/b)

| Variant | Package and entrypoint | Automated result |
|---|---|---|
| (a) Node → HTTP | `artifacts/j-0b-remote.mcpb`; `server/index.mjs` imports bundled `mcp-remote/dist/proxy.js`; args select `http://127.0.0.1:${user_config.port}/mcp`, `--allow-http`, `--transport http-only` | Manifest validates; unpacked archive initializes, lists tools/resources, reads the View and executes create/get against the generated HTTP daemon. |
| (b) Native stdio | `artifacts/j-0b-stdio.mcpb`; `server.type = binary`; command `${__dirname}/server/widget-app-stdio` | Manifest validates; unpacked arm64 executable initializes and performs the same resource/tool operations without an HTTP daemon. |

Both manifests use stdio from Desktop's perspective. Variant (a) needs the
separately started daemon and its explicit port. Variant (b) opens its SQLite
store and passes the same `WidgetServer` to
`server.serve(rmcp::transport::stdio())`; it does not duplicate service handlers.
Its default database is `sc-runtime-j0b-stdio.db` in Rust's platform temp
directory. Both archive paths above are relative to the local scratch directory.

**Variant that renders in Claude Desktop:** unmeasured, run-phase-j.11.
The [reported Desktop issue](https://github.com/anthropics/claude-ai-mcp/issues/1435)
distinguishes plugin-bundled local servers from `.mcpb` extensions. That report
motivates these packages; it is not proof that our View renders.

## list_resources required (y/n)

**No for a direct read of the known View URI in the tested protocol client;
Claude Desktop: unmeasured.** `J0B_OMIT_LISTING=1` returns an empty resource
list, while `resources/read` still returns the full View. The tools continue to
advertise `_meta.ui.resourceUri`. This ablation does not remove the
`resources/list` handler or make it return Method Not Found.

The [MCP Apps specification](https://github.com/modelcontextprotocol/ext-apps/blob/main/specification/2026-01-26/apps.mdx#resource-discovery)
allows UI-only resources to be omitted from the resource listing. Keep a
`list_resources` implementation in the generated template for host discovery;
this experiment supplies no evidence to delete it.

## resources capability required (y/n)

**No for explicit list/read calls in the tested SDK client; Claude Desktop:
unmeasured.** With `J0B_OMIT_CAPABILITY=1`, initialize omits `resources`, yet
that client's explicit list/read calls still succeed. This says nothing about
whether a host chooses to discover resources. Keep `resources: {}`, `tools: {}`
and the UI extension in the normal advertised capabilities.

## structuredContent passed to the View (y/n)

**Yes through the controlled ext-apps test host on both variants; Claude
Desktop: unmeasured.** The tests instantiate the real ext-apps `App` and
`AppBridge`, connected with linked SDK in-memory transports. The shared View
action calls `App.callServerTool({name: "widget_create", arguments: {name}})`;
the bridge forwards it to each unpacked extension's live server. The resulting
success envelope has the stored name/id. A subsequent `widget_get` returns the
same envelope. A blank-name call returns an error envelope with `isError: true`.
The tests also send the real get result through `AppBridge.sendToolResult` and
assert that `App.ontoolresult` receives its `structuredContent` unchanged.

This is a controlled host protocol test, not a browser rendering test. The
HTML's submit handler uses that same action and displays the returned result.
The built HTML is **216,860 bytes**, has no external script or stylesheet
reference, and is returned byte-for-byte by `resources/read`. This is neither
a 1 MB host-load measurement nor a largest-list-result measurement.

For REQ-UI-0001, retain `mcpClient`'s use of `structuredContent` as the envelope;
retain `CLIENT.TOOL_ERROR` when it is absent. The successful protocol round trip
does not justify inferring an envelope from text or asserting Desktop parity.

## Exact get_info / initialize JSON that worked

Both transports negotiated protocol `2025-11-25` and returned these fields:

```json
{
  "protocolVersion": "2025-11-25",
  "capabilities": {
    "resources": {},
    "tools": {},
    "extensions": {
      "io.modelcontextprotocol/ui": {
        "mimeTypes": ["text/html;profile=mcp-app"]
      }
    }
  },
  "serverInfo": {"name": "j-0b-widget", "version": "0.1.0"}
}
```

In rmcp 3.13 the non-deprecated `get_info` return type is `ServerConfig`
(`ServerInfo` remains an alias). `read_resource` returns
`Result<ReadResourceResponse, ErrorData>` by converting a `ReadResourceResult`.
`#[tool(meta = ui_tool_meta())]` works with rmcp-macros 3.13.0; the helper returns
`MetaObject`, using `.into()` on the JSON map. The create/get metadata is:

```json
{"ui":{"resourceUri":"ui://widget/view.html","visibility":["model","app"]}}
```

The listing and read contents use MIME `text/html;profile=mcp-app` and
`_meta.ui.csp = {"connectDomains":[],"resourceDomains":[]}`. The View communicates
only through tools; it needs no direct backend connection.

## Helpers kept and stdio decision (Q10)

Keep **`mcp_app::resource` and `mcp_app::capabilities`** in the sc-command bead,
as well as its existing planned `MIME`, `ViewUri`, `contents` and `tool_meta`.
The normal resource listing/contents and capability JSON above are the useful
inputs to those helpers. Keep application `ServerHandler` methods and transport
composition in the generated daemon. No extra wrapper, macro or host-specific
helper is indicated by this spike.

**Q10: use `mcp-remote` by default; native stdio remains scratch-only.** The
bridge preserved UI metadata, resource contents and structured tool envelopes
while retaining the one HTTP daemon/store. The native transport also works at
the protocol level, but supplies no demonstrated product advantage requiring a
second production entrypoint or a change to the current stdio-client scope.
A later Desktop failure is handled under run-phase-j.11, without holding
sc-command helpers or the template sprint.

## Validation

Run in the scratch `j-0b/` directory:

```sh
npm run build
cargo build -p widget-app-daemon --bins
npm run bundle
npm test
```

All passed. `npm run bundle` validates and packs both manifests. `npm test`
unpacks both packages, invokes their declared commands, and passes **3/3 tests**
(two live transport tests and one test containing the two discovery ablations).
The same tests were rerun at the committed scratch revision above. Probes wait
for readiness/protocol events; 120-second test limits are failure-only guards.
The Cargo build used the lane after apyr explicitly released it, then released
it to runt. No workspace-wide test/lint or independent QA is claimed here.

Only this result file lands on the feature/wave branch: production crate delta
is zero. Rand's Desktop screenshot/transcript, actual rendering variant,
Desktop discovery results, 1 MB load and largest-list measurements remain on
run-phase-j.11, which is explicitly non-blocking.
