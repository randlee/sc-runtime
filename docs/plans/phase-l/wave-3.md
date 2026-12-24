# Phase l, wave 3 design: Python bridge and sc_runtime helper

Prototypes, both stacked on wave 2 (7c8140b):
- python-bridge: `scratch/phase-l-wave-3-bridge` d164299 (src 1103, tests 959 lines).
  Gates: fmt, `clippy -p sc-script --all-targets -D warnings`, `cargo test -p sc-script`
  (8 unit, 15 monty, 20 python_engine, 5 python_runtime, 2 doc); python suites 20/20 runs
  and 8 parallel loops of 5. Not run: a real `uv run`, sc-lint budgets, cargo-deny, Windows.
- python-helper: `scratch/phase-l-wave-3-helper` ade0ecf (python src 604, tests+cases 195,
  uv.lock 174). Gate: `uv run pytest -q` 8 passed (CPython 3.14.9). Not run: just test, CI.

Records: REQ-SCR-0001, 0005-0009, 0011, 0012, 0014, REQ-RUN-0004, 0390, 0701,
REQ-RT-0026, ADR-RUN-0034; rulings R9, R14, R18.

## python-bridge public API (binding)

```rust
pub const DEFAULT_POOL_SIZE: NonZeroUsize; // 4
pub enum EndpointMode { PerCall, Shared, Named(String), Dedicated(NonZeroUsize) }
#[derive(Clone)] pub struct PythonEngine; // impl ScriptEngine
impl PythonEngine {
  pub fn builder() -> PythonEngineBuilder; // uv, project_dir "scripts", shared pool 4, all Shared
  pub fn live_workers(&self) -> usize;     // started, not reaped
  pub fn spawned_workers(&self) -> u64;
}
impl PythonEngineBuilder {
  pub fn project_dir(self, impl Into<PathBuf>) -> Self;
  pub fn interpreter<I, S>(self, program: impl Into<OsString>, args: I) -> Self; // replaces `uv run --project <dir> python`
  pub fn default_mode(self, EndpointMode) -> Self;
  pub fn shared_pool_size(self, NonZeroUsize) -> Self;
  pub fn pool(self, impl Into<String>, NonZeroUsize) -> Self;
  pub fn endpoint(self, impl Into<String>, EndpointMode) -> Self;
  pub fn build(self) -> Result<PythonEngine, ScriptError>; // InvalidArgument: undeclared pool, empty program
}
```

## Wire protocol (binding; bridge and helper implement exactly this)

JSON-RPC 2.0, one JSON object per `\n`-terminated UTF-8 line, max 16 MiB. Host→worker on
stdin, worker→host on stdout; stderr inherited, no protocol.

| Message | Shape |
|---|---|
| run (host→worker) | `{"jsonrpc":"2.0","id":<u64>,"method":"run","params":{"endpoint":str,"source":{"path":str,"hash":hex,"text":str},"input":<json>}}` |
| host call (worker→host) | `{"jsonrpc":"2.0","id":"w<n>","method":<METHODS except log>,"params":{...}}` |
| host reply ok / error | `{"id":same,"result":v}` / `{"id":same,"error":{"code":int,"message":str,"data":{"kind":str,...}}}` |
| log (worker→host) | notification `{"jsonrpc":"2.0","method":"log","params":{"level","message","fields"}}`, no reply |
| result (worker→host) | `{"id":<run id>,"result":[{...}]}` — list of exactly one object |
| error (worker→host) | `{"id":<run id>,"error":{"code":-32000,"message":str,"data":{"kind":"script","traceback":str}}}` |

Error codes/kinds: -32001 access_denied, -32002 config_denied, -32602 invalid_argument
(including unknown method), -32004 not_found, -32005 storage, -32000 host/script.
Protocol violations (bad JSON, wrong run id, non-log notification, EOF, oversize) kill the
worker and fail the call.

## Settled choices (binding)

- The run request carries the script text; the worker never reads the file.
- Script convention (replaces the prototype's globals): a script file defines
  `def handle(input: dict, host: Host) -> dict`. The worker is the helper package's
  `serve()`, which execs the text, calls `handle`, and wraps the dict as `[dict]`. The
  bridge's `worker.py` becomes a thin bootstrap that imports `sc_runtime` and calls `serve()`.
- `sc_runtime.load_endpoint(path)` returns the `handle` function, so pytest runs a script
  file with `fake_host` and no daemon (REQ-SCR-0009, helper finding F4).
- Python `log(message, level="info", **fields)`. A Python script may catch `HostError`;
  a Monty script cannot. The parity docs state this difference.
- Worker protocol on private dups of fd 0/1; fd 1 → stderr, fd 0 → /dev/null.
- Hot reload per (path, hash): idle stale workers killed at checkout, busy at release.
- Pools keyed by (pool id, writes?); size enforced by semaphore; lazy start. Workers are
  killed, never closed gracefully; kills are reaped on the engine `TaskTracker`; shutdown
  waits on it (R14). Uv default `uv run --project <dir> python -u -c <bootstrap>`.
- Tests observe kills through `live_workers`, `spawned_workers` and `kill -0 <pid>`
  (unix); every test writes scripts in a per-process directory.

## Rulings on findings (applied to the cut)

- W3-F1: the list-of-one check moves out of `MontyEngine::run` into the runtime
  (`ScriptEngine::run` returns the raw result list); both engines lose their copies. Core bead.
- W3-F2: `ScriptError::Engine { message }` added for start failure and worker death. Core bead.
- W3-F3: the runtime alone enforces the deadline; `PythonEngine` honours only `cancel`
  (the runtime cancels on deadline). Removes the double race.
- W3-F4: sc-script `Cargo.toml` drops sc-command `test-util` (W2-F3); core bead.
- W3-F5: `tests/monty_runtime.rs` uses a per-process script directory (no shared
  CARGO_TARGET_TMPDIR path). Core bead.
- W3-F6: `cases.json` is generated: `Case` derives `Serialize`, a Rust test writes
  `crates/sc-script/python/tests/cases.json` and fails when it differs. Core bead writes the
  test; helper bead consumes the file.
- W3-F7: REQ-RUN-0390 holds: CI only installs uv; the pytest suite runs from `just test`.
  The python-helper track owns the root `justfile` test entry for it.
- W3-F8: a real-uv smoke test (one Python endpoint through `uv run` against a committed
  `scripts/pyproject.toml` + `uv.lock`) is a python-bridge test, run under `just test`.
- Line budget: python/mod.rs may split into mod.rs + engine.rs; no shared-crate moves.
