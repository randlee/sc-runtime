# sc-runtime-desktop

A Tauri plugin with one command, `call(op, input)`, forwarding existing daemon
operations through `sc-transport`. It adds no backend or operation.

Call `Bridge::attach_or_host(endpoint, host).await` during application setup.
The host closure receives a cancellation token and a one-shot bound-endpoint
callback. Run the application daemon with that token and callback, returning its
result as `Result<(), sc_error::Error>`. Host errors pass through unchanged. The callback must run promptly after binding.
A reachable daemon is attached without calling the closure. If startup ends
before binding, one final health probe allows attachment to another instance.
A host-reported lock failure retains its original `RUNTIME.LOCK_HELD` code.

Manage the returned bridge with `app.manage(bridge)`, register
`sc_runtime_desktop::plugin()`, and grant the window `sc:allow-call` in its
Tauri capability. Invoke `plugin:sc|call` with `{ op, input }`.
Operation paths use `sc_command::op_path`; invalid names return `INPUT.INVALID`
without sending a request. Other daemon envelopes pass through unchanged.

The plugin prevents the first exit, awaits `Bridge::shutdown`, then uses the
requested exit code (or 0 when none was requested). A shutdown failure exits
with status 1, which is the plugin's whole report. Attached daemons keep
running. A hosted daemon is cancelled and joined before exit. Applications
using the bridge without the plugin must call `shutdown` themselves.

Linux builds need WebKitGTK 4.1 development packages; CI installs them through
the repository's native dependency action. Window behavior remains a manual
presentation check.
