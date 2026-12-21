# sc-runtime-desktop

A Tauri plugin with one command, `call(op, input)`, forwarding existing daemon
operations through `sc-transport`. It adds no backend or operation.

Call `Bridge::attach_or_host(endpoint, host).await` during application setup.
The host closure receives a cancellation token and a one-shot bound-endpoint
callback. Run the application daemon with that token and callback, returning its
result as `Result<(), String>`. The callback must run promptly after binding.
A reachable daemon is attached without calling the closure. If startup ends
before binding, one final health probe allows attachment to another instance.
A lock holder that has not bound yet produces `DESKTOP.HOST_FAILED`.

Manage the returned bridge with `app.manage(bridge)`, register
`sc_runtime_desktop::plugin()`, and grant the window `sc:allow-call` in its
Tauri capability. Invoke `plugin:sc|call` with `{ op, input }`.
Operation paths use `sc_command::op_path`; invalid names return `INPUT.INVALID`
without sending a request. Other daemon envelopes pass through unchanged.

The plugin prevents the first exit, awaits `Bridge::shutdown`, then exits with
status 0 (1 on a shutdown error). Attached daemons keep running. A hosted daemon
is cancelled and joined before exit. Applications using the bridge without the
plugin must call `shutdown` themselves.

The Tauri versions, build script, generated command permission, and exit guard
come from the j-0a spike. Adapter tests run real fixture daemons without creating
a window. Linux builds need WebKitGTK 4.1 development packages; CI installs them
through the repository's native dependency action. Window behavior remains a
manual presentation check, tracked separately in run-phase-j.11.
