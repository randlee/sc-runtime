# j-0a Tauri attach-or-host spike

Bead `run-phase-j.1.7` tests PRD decision D2 and the Phase J P8/P9 hosting design for j-6 and j-8a. The prototype lives on [scratch/phase-j-0a](https://github.com/randlee/sc-runtime/tree/scratch/phase-j-0a) and stays off the wave branch. The generated SQLite widget app uses its existing daemon composition, store, and HTTP routes. The spike's local `DaemonBuilder::shutdown_on(CancellationToken)` uses the runtime's existing shutdown path with process signal listeners enabled. The production API is tracked by j-2.

## Decision

**Go for in-process hosting.** On the hosted Linux runner, closing the Tauri window completed the daemon run and host join, released `daemon.lock`, and allowed a new app to host again at the same root and endpoint. While the first app hosted the daemon, a second app attached and closed while the daemon stayed healthy. SIGINT stopped the restarted daemon and exited the window after a successful join. This confirms the lifecycle direction for P8 and P9. License approval is tracked separately.

## Results by task

Hosted Ubuntu 26.04 x86_64 ran revision `dff73d90ea17cb69985163a32f56fb2152c7fa46` with Rust 1.98.1. The Linux and xwin jobs both passed. The lifecycle tests use listener readiness and process exit rather than fixed startup delays. [Scratch CI run](https://github.com/randlee/sc-runtime/actions/runs/50581422511)

| Task | Platform | Command | Exit | Observation |
| --- | --- | --- | --- | --- |
| 1. Build and forward a call | Ubuntu 26.04, macOS 27.2.1 | `cargo build --locked -p widget-app-desktop`; Ubuntu: `xvfb-run -a python3 webdriver.py target/debug/widget-app-desktop` | 0 | Both builds succeeded. The WebView created a widget and returned the same get envelope as direct HTTP. |
| 2. Close and release lock | Ubuntu 26.04, macOS 27.2.1 | `python3 smoke.py <desktop-binary>` under `xvfb-run -a` on Linux | 0 | Window close joined the daemon after `run` returned `Ok`. The lock probe succeeded after exit. A fresh app held the same root lock and bound the same endpoint. |
| 3. Ctrl-C | Ubuntu 26.04, macOS 27.2.1 | Same lifecycle smoke, delivering SIGINT to the replacement app | 0 | The installed daemon listener handled SIGINT. The daemon returned `Ok` and the desktop exited successfully after the join. |
| 4. Plugin permission | Ubuntu 26.04 | `xvfb-run -a python3 webdriver.py target/debug/widget-app-desktop`, then rebuild without `sc:allow-call` and rerun with `--denied` | 0 for each test | The generated permission allowed the invocation with the capability entry. Omitting that entry gave `sc.call not allowed`. |
| 5. Second instance attaches | Ubuntu 26.04, macOS 27.2.1 | Same lifecycle smoke | 0 | The second binary printed `ATTACHED` and exited. The original daemon still returned healthy and held the root lock until its own window closed. |
| 6. CI setup and Windows cross-check | Hosted Ubuntu 26.04 | `apt-get install` with the packages below, `time cargo +1.98.1 build --locked -p widget-app-desktop`, WebDriver, and the workspace xwin command below | 0 | The clean desktop build took 1m 49.984s. WebKitGTK and its WebDriver package were both 2.52.6. The workspace xwin check still passed with Tauri. |
| 7. Workspace policy | macOS 27.2.1 | `cargo deny check` before and after adding the scratch Tauri member | 0 baseline; 1 with Tauri | Five MPL-2.0 packages rejected, with zero advisory, ban, or source failures. |
| 8. Hosting decision | Hosted Ubuntu 26.04 | Lifecycle and WebDriver commands above | 0 | Go for P8 and P9. |

The first hosted install attempt returned 100 because `ubuntu-latest` had moved to Ubuntu 26.04, which uses `webkitgtk-webdriver`. The retry used that package. A local Ubuntu 24.04 build also succeeded, but the Colima VM ran out of memory while running two x86_64 desktop processes under emulation. The hosted Linux result supplies the decision evidence. [First hosted setup attempt](https://github.com/randlee/sc-runtime/actions/runs/50581302396/job/156074851525)

```text
Finished `dev` profile [unoptimized] target(s) in 1m 49s
real    1m49.984s
12578: ATTACHED
attached app exited and original daemon is still healthy
11837: DAEMON_RUN=Ok(())
11837: HOST_JOIN=Ok(Ok(()))
12688: listening on http://127.0.0.1:43859
replacement daemon bound the same endpoint and held the same root lock
12688: DAEMON_RUN=Ok(())
12688: HOST_JOIN=Ok(Ok(()))
SIGINT closed the shell after daemon run returned Ok
plugin:sc|call and HTTP returned identical widget.get envelopes
plugin:sc|call create: {'invokeError': 'sc.call not allowed. Permissions associated with this command: sc:allow-call'}
missing sc:allow-call rejected plugin:sc|call
```

## What j-6 and j-8a should carry forward

- The scratch desktop uses `tauri = "=2.13.1"`, `default-features = false`, and `features = ["wry", "x11"]`. The plugin's runtime dependency on `tauri` has default features disabled and no explicit features. Its build dependency is `tauri-plugin = "=2.8.1"` with `features = ["build"]`. The app build dependency is `tauri-build = "=2.8.1"` with its default JSON config feature. The lockfile resolved `tauri-runtime-wry` 2.14.0.
- The generated template daemon exposes `widget.create` and `widget.get`. The command `plugin:sc|call` forwards the request via `sc_transport::Client::post` to the daemon's `/ops/<op>` path.
- For a hosted daemon, handle `RunEvent::ExitRequested` by preventing the first exit, cancelling the token, awaiting the host task, recording completion, and calling `app_handle.exit(0)` after success. The exit callback allows this second exit. When SIGINT stops the daemon first, the host task requests shell exit and the same callback joins it. An attached app exits without sending a shutdown request to the daemon.
- On Ubuntu install `libwebkit2gtk-4.1-dev`, `libxdo-dev`, `libssl-dev`, `libayatana-appindicator3-dev` and `librsvg2-dev` alongside the standard C and Rust toolchains and `pkg-config`. For WebDriver, install `xvfb`, `xauth`, and `webkitgtk-webdriver` on Ubuntu 26.04 (`webkit2gtk-driver` on Ubuntu 24.04). Run `tauri-driver` 2.2.0 with `/usr/bin/WebKitWebDriver`. [Ubuntu 26.04 driver package](https://packages.ubuntu.com/resolute/webkitgtk-webdriver) · [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) · [Tauri WebDriver manual setup](https://v2.tauri.app/develop/tests/webdriver/manual-setup/)
- The workspace license gate rejected five MPL-2.0 packages in the scratch Tauri graph. The decision on policy or dependency changes is `run-phase-j.63`.

Plugin `build.rs` generates `allow-call` and `deny-call` for the `sc` plugin:

```rust
fn main() {
    tauri_plugin::Builder::new(&["call"]).build();
}
```

The scratch app's `build.rs` calls `tauri_build::build()`. Its `capabilities/default.json` is:

```json
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": ["sc:allow-call", "core:window:allow-close"]
}
```

`sc:allow-call` is the desktop bridge permission. `core:window:allow-close` is present for the scratch HTML Close button.

## macOS evidence

macOS 27.2.1, arm64, rustc 1.98.1. The smoke harness waits for the daemon's bound receipt, then exercises the native Tauri window-close API, checks the existing lock with a nonblocking lock probe, and sends SIGINT directly to the restarted app.

```text
$ CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=/tmp/sc-j0a-mac-target cargo build --locked --manifest-path spike-app/Cargo.toml -p widget-app-desktop
Finished `dev` profile [unoptimized] target(s) in 5.03s
$ python3 spike-app/smoke.py /tmp/sc-j0a-mac-target/debug/widget-app-desktop
53123: listening on http://127.0.0.1:43859
53267: ATTACHED
attached app exited and original daemon is still healthy
53123: DAEMON_RUN=Ok(())
53123: HOST_JOIN=Ok(Ok(()))
53354: listening on http://127.0.0.1:43859
replacement daemon bound the same endpoint and held the same root lock
53354: DAEMON_RUN=Ok(())
53354: HOST_JOIN=Ok(Ok(()))
SIGINT closed the shell after daemon run returned Ok
```

The macOS lifecycle command passed again on a second run.

## Workspace license check

`cargo deny check` returned 0 on the scratch workspace before adding a workspace member with the Tauri dependency. With the member and the feature set above it returned 1:

```text
advisories ok, bans ok, licenses FAILED, sources ok
```

All five errors are license rejections for MPL-2.0. The rejected packages are `cssparser` 0.38.0, `cssparser-macros` 0.7.1, `dtoa-short` 0.3.5, `option-ext` 0.2.0 and `selectors` 0.41.0. The repository's `deny.toml` is unchanged.

## Windows cross-check

On `ubuntu-latest`, the root workspace with the scratch Tauri member passed the repository's xwin command. Preserve the existing SQLite exclusion. The runner checked `webview2-com` and `tauri-spike-policy` for `x86_64-pc-windows-msvc`. [xwin job](https://github.com/randlee/sc-runtime/actions/runs/50581422511/job/156075225395)

```text
$ cargo +1.98.1 xwin check --workspace --exclude sc-runtime-db-sqlite --target x86_64-pc-windows-msvc
Checking webview2-com v0.39.1
Checking tauri-spike-policy v0.6.0
Finished `dev` profile [unoptimized] target(s) in 1m 44s
```
