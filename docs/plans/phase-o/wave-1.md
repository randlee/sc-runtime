# Phase O, wave 1 design

Status: draft for the wave-1 cut. Inputs: `plan.toml` (wave 1 tracks),
`decisions.md` (D1-D30), `anchors.md`, the records each track lists, and the code
at `origin/develop` c600f85.

Conventions: `[REQ-...]` names the records an item satisfies; `Dn` names a
decision; **OPEN:** marks a choice no record or decision settles, with the
recommendation (developers implement it unless pyr rules otherwise on the
decision bead); **Prototype:** marks an item proven in the scratch branch.

## 0. Prototype evidence

Scratch branch `scratch/phase-o-wave-1-proto` (worktree
`/Users/randlee/github/sc-runtime-worktrees/scratch/phase-o-wave-1`, off
origin/develop c600f85), pushed:

| Commit | Content |
| --- | --- |
| `dafae62` | sc-invoke: `SessionOptions`, `spawn_session_with`, `Session::terminate`, Unix and Windows `Tree::terminate_group` |
| `3402cf2` | sc-ai: `PermissionMode`, `Profile.permission`, `new_native_session_id`, `AI.CLAUDE_UNAUTHENTICATED`, `EventSink` 100 ms flush, flush tests, snapshots, boundaries |
| `c660445` | `wizard/fixtures/sqlite-cron.json` |

Developers take the code from these commits; the snippets below are the
contract. Prototype results: `cargo test -p sc-invoke -p sc-ai` passes (sc-ai lib
60 passed, 1 ignored which is pre-existing; sc-invoke lib 36, `contract.rs` 15,
doctests 3 and 1). `cargo test -p sc-ai --features ollama` 69 passed. `cargo
clippy -p sc-invoke -p sc-ai --all-targets -- -D warnings` clean, also
`--all-features` for sc-ai. `cargo check` and `clippy` for
`--target x86_64-pc-windows-msvc` on sc-invoke are clean (compile only).

Not verified: anything at Windows run time; the Windows `CTRL_BREAK` delivery to
a console-less daemon; the `just new` generation of the cron fixture (started,
not finished when this was written; see 6); the designs for invoke-grandchild,
gen-path and error-conformance are designs only, not prototyped.

## 1. Track invoke-line-limit [REQ-INV-0007, REQ-INV-0013, REQ-INV-0015]

D4: the caller sets the session line limit; the default stays 64 KiB. Existing
callers keep 64 KiB with no source change.

Changed and new pub items in `crates/sc-invoke/src/session.rs`, exported from
`lib.rs`:

```rust
/// Options for a session spawn. `Default` keeps today's behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionOptions { line_limit: usize }

impl SessionOptions {
    /// Default line limit is `MAX_OUTPUT_BYTES` (64 KiB).
    pub const fn new() -> Self;
    /// Bytes per stdout line, terminator not counted.
    pub const fn with_line_limit(self, bytes: usize) -> Self;
    pub const fn line_limit(&self) -> usize;
}
impl Default for SessionOptions { /* new() */ }

pub async fn spawn_session_with(
    spec: LaunchSpec, env: EnvPolicy, cancel: CancellationToken, options: SessionOptions,
) -> Result<Session, Error>;
// spawn_session(spec, env, cancel) now delegates with SessionOptions::default().
```

- Choice: a builder struct plus a second spawn function, not a new parameter on
  `spawn_session`. The parameter would break every caller and the CI-checked
  `docs/api/sc-invoke.txt`; the struct lets later options land without a break.
  `SessionOptions` is not `#[non_exhaustive]` because the field is private.
- `next_line` uses `self.line_limit` and `saturating_add(1)` so `usize::MAX`
  cannot overflow. The terminator is not counted. Over-limit keeps the existing
  error code; only the message changed to "line exceeds the session line limit".
- Path amendments for plan.toml: `crates/sc-invoke/Cargo.toml`,
  `crates/sc-invoke/src/process.rs`, `Cargo.lock` (shared with the terminate
  work below, which the prototype put in the same bead).
- `docs/api/sc-invoke.txt` is CI-compared (public-api.yml); regenerate with
  `cargo +nightly-2026-10-02 public-api -p sc-invoke --all-features -sss --color never`.
  The prototype commit carries the regenerated file.

Tests (in `session.rs`, deterministic, no timing):

- `default_limit_is_unchanged_and_a_raised_limit_accepts_one_mebibyte`: a
  64 KiB line passes under default; a 1 MiB line is refused under default and
  accepted under `with_line_limit(1 MiB + 1)`.
- `lowered_limit_counts_bytes_without_the_terminator`: limit 4 accepts `abcd\n`
  and refuses `abcde\n`.
- Doctest on `SessionOptions`.

### Session::terminate [REQ-INV-0013, REQ-INV-0015; D22, D27]

```rust
impl Session {
    /// Ask the whole process group to stop: SIGTERM to the group on Unix,
    /// CTRL_BREAK_EVENT to the child's process group on Windows. Never a hard
    /// kill. Returns Ok when the session already ended. The session still ends
    /// through child exit, `kill`, cancellation or drop.
    pub async fn terminate(&mut self) -> Result<(), Error>;
}
```

- The supervisor task owns the `Tree`, so `terminate` sends a oneshot ack over
  an `mpsc::Sender<TerminateRequest>` (`type TerminateRequest =
  oneshot::Sender<io::Result<()>>`). `supervise` loops in `select!` with
  `biased`: child wait, then cancel, then drop, then the request arm. After
  answering it keeps waiting. No hard kill is added; `kill` remains the only
  hard path.
- Unix: `Tree::terminate_group` calls `self.child.signal(libc::SIGTERM)`
  (process-wrap `ChildWrapper::signal`, `killpg` through `ProcessGroup`); a
  missing group (`ESRCH`) maps to `Ok(())`.
- Windows: `spawn_tree` wraps `CreationFlags(CREATE_NEW_PROCESS_GROUP)` (process-wrap
  feature `creation-flags`) before `JobObject`; `terminate_group` calls
  `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid)` from `windows = "0.62"`
  (features `Win32_System_Console`, `Win32_System_Threading`, a
  `cfg(windows)` dependency).
- Error mapping: a failed signal becomes `INVOKE.SPAWN_FAILED` through the
  existing `failure()` helper. No new code (choice; a new code would need a
  catalog row and docs for a path no caller distinguishes).
- **OPEN (unsafe):** `GenerateConsoleCtrlEvent` is `unsafe fn`, and the crate has
  `#![forbid(unsafe_code)]`. The prototype changes it to `#![deny(unsafe_code)]`
  and gives the one call `#[expect(unsafe_code, reason = ...)]` with a SAFETY
  comment. Recommended. Alternative: a tiny separate crate holding the FFI, which
  costs a crate for one call. pyr rules on this.
- **OPEN (Windows):** `CTRL_BREAK_EVENT` reaches only processes that share the
  caller's console; a console-less daemon gets an error (mapped to
  `SPAWN_FAILED`). The Windows path is compile-checked only. Recommended: accept
  and document it; a Windows CI run decides whether a fallback is needed.

Tests (Unix, `session.rs`):

- `terminate_sends_sigterm_to_the_group_and_the_session_ends_on_child_exit`: the
  child prints `ready`, traps SIGTERM and prints `terminated` then exits; the test
  reads `ready`, calls `terminate`, reads the `terminated` marker, reads EOF,
  `wait` returns a successful `Exited`; a second `terminate` after the end is
  `Ok`. Everything is driven by pipe reads; no sleeps.
- `terminate_is_not_a_hard_kill`: the child ignores SIGTERM; after `terminate`
  the test writes `after` and reads `alive after` (the child is still running),
  then `kill` yields `Cancelled`.

Path amendments: `crates/sc-invoke/src/lib.rs`, `src/process.rs`.

## 2. Track invoke-grandchild [REQ-INV-0013, REQ-INV-0015; D9, D21, D27]

Goal: prove the timeout from `execute_with` (the real path) kills the child and
its grandchild, not only the supervisor in isolation.

Existing coverage: `contract.rs` has a Unix FIFO harness
(`running_tree`, `exists`, `streams_closed`) and a cancel test; `process.rs` has a
controlled-expiry test; `spec.rs` has a Recorder test proving `execute_with`
forwards the timeout.

Design (design only, not prototyped):

- **T1**, in the `spec.rs` tests module, Unix only, `multi_thread`. A test
  `Supervisor` delegates to the real `process::supervise(spec, async {
  expire_rx.await; StopReason::TimedOut })` and records the forwarded timeout. The
  child redirects stdout and stderr to FIFOs the test reads, forks a grandchild,
  prints `"{child} {grandchild}"` on stdout, and blocks on a hold FIFO the test
  holds open read-write (D21: never stdin). The test reads the pid line, asserts
  the child exists by pid, fires the expiry oneshot, expects `execute_with` to
  return `codes::TIMED_OUT`, then checks EOF on the inherited stdout and stderr
  FIFOs (this shows the grandchild exited, D27: only the child is checked by pid)
  and that the child pid no longer exists.
- **T2**, in `contract.rs`: register `ProcessInvoker` in `Invokers`, job timeout
  1 ms, child blocks forever on a socketpair read. Expect `INVOKE.TIMED_OUT`.
  It does not assert the grandchild (avoids a 1 ms race, D9). If the timeout were
  not forwarded the test would hang and the existing HangGuard would fail it.
- Factor the FIFO harness into `crates/sc-invoke/tests/support/tree.rs`, shared by
  `#[path]` (precedent: sc-ai `ops.rs` includes its tests this way); the existing
  contract cancel test is adapted to `start(timeout, run)`, which takes a closure
  that spawns the job task.
- Path amendment: `crates/sc-invoke/tests/support/tree.rs`.
- Not added: a cancel variant (out of track scope); a Windows variant (the FIFO
  harness is Unix only, as in the precedent).

## 3. Track ai-session-core [REQ-AI-0035, REQ-AI-0036, REQ-AI-0037; D2, D3, D19, D25]

`crates/sc-ai/src/profile.rs`:

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode { #[default] Ask, Auto }

pub struct Profile { /* existing fields */ #[serde(default)] pub permission: PermissionMode }
```

An unknown value (for example `yolo`) is a deserialization error (tested).
`ProfileView` is unchanged: permission is not exposed through the view
(**OPEN**, recommended: nothing reads it there yet; add it when a consumer exists).

`crates/sc-ai/src/session_id.rs` (new), re-exported as
`sc_ai::new_native_session_id`:

```rust
/// Hyphenated lowercase UUID text whose first 48 bits are `started_ms`
/// (the ULID timestamp layout), remaining bits random.
pub fn new_native_session_id(started_ms: u64) -> String;
```

- Built from `ulid::Ulid::from_datetime(UNIX_EPOCH + Duration::from_millis(started_ms))`
  bytes; version and variant bits are not set (choice: keeping all 80 random bits
  preserves uniqueness, and the consumer, a native CLI session id, needs only the
  UUID text shape; a version-7 layout is the alternative and costs 6 bits).
- ulid floor `>=1.2` (verified with 1.2.1 and 3.0.0; the lock resolves 3.0.0).
  `crates/sc-ai/Cargo.toml` gains `ulid`; `boundaries/sc-ai/sc-ai.toml`
  `allowed_dependencies` gains `"ulid"` (D19). NFR-RUN-0003 ulid row satisfied by
  the existing workspace pin.
- Tests: the first 48 bits equal the ULID timestamp with a 16-byte round trip;
  the id has UUID shape and the given start time; doctest.

`AI.CLAUDE_UNAUTHENTICATED` [REQ-AI-0013, D5]: new row in `crates/sc-ai/src/error.rs`:

```rust
CLAUDE_UNAUTHENTICATED wire "AI.CLAUDE_UNAUTHENTICATED" => UNAUTHENTICATED, Error,
  "the Claude Code installation is not signed in",
  "Sign in with `claude auth login` or set ANTHROPIC_API_KEY in the profile environment, then retry.";
```

Test: cataloged, has the hint, carries no detail payload.

Path amendments for plan.toml (ai-session-core): `crates/sc-ai/src/lib.rs`
(`mod session_id`, `pub use profile::{PermissionMode, Profile}`,
`pub use session_id::new_native_session_id`); every `Profile { .. }` literal gains
`permission: PermissionMode::Ask` in `crates/sc-ai/src/sse.rs`,
`crates/sc-ai/tests/core/codex.rs`, `tests/core/mod.rs`, `tests/codex/mod.rs`
(two sites), `tests/ollama/mod.rs`, and
`template/crates/daemon/tests/support/ai.rs`.

D25/D13 adjustment: `docs/api/sc-ai.txt` is updated in this wave; the full
export list (PermissionMode, new_native_session_id, ClaudeAdapter, PiAdapter) is o-4's
(hardening STEP1-R3; the wave-3 ai-facade track is removed). (Superseded: o-4 adds sc-ai to the CI public-api loop, D33; each surface-changing sprint regenerates docs/api/sc-ai.txt as its last commit.) Original note: `sc-ai` is not in the CI public-api loop (`public-api.yml`
lists sc-config, sc-transport, sc-command, sc-runtime, sc-runtime-desktop,
sc-storage, sc-runtime-db-sqlite, sc-runtime-db-sqlx, sc-invoke, sc-cron,
monty-invoke, sc-script), so `sc-ai.txt` is maintained by hand-run
`cargo +nightly-2026-10-02 public-api -p sc-ai --all-features -sss --color never`
but not CI-compared. The snapshot also shows `EventStream` changing from a tuple
struct to a named-field struct (section 4).

## 4. Track ai-flush [REQ-AI-0013 batching; D6, D9]

`crates/sc-ai/src/adapter.rs`. Today `EventSink` flushes text at 4096 bytes or
before a non-text event; short text can sit unflushed. Add a 100 ms time flush
inside `EventStream::recv` (D6).

```rust
pub(crate) const TEXT_FLUSH_DELAY: Duration = Duration::from_millis(100);

struct SinkState {
    tx: mpsc::UnboundedSender<AdapterEvent>, text: String,
    deadline: Option<Instant>,   // tokio::time::Instant
    armed: Arc<Notify>,
}
pub struct EventSink(Arc<Mutex<SinkState>>);                 // unchanged shape
pub struct EventStream { rx: UnboundedReceiver<..>, state: Weak<Mutex<SinkState>>, armed: Arc<Notify> }
```

- `send` of text: the 4096-byte flush is unchanged. Otherwise, if no deadline
  is set and the buffer is non-empty, set `deadline = now + TEXT_FLUSH_DELAY` and
  `armed.notify_one()`. Later text does not extend the deadline. A non-text event
  flushes text first; every flush clears the deadline.
- `recv` loops. No deadline: `select! { biased; rx.recv(); armed.notified() =>
  continue }`. Deadline set: `select!` of `rx.recv()` against
  `sleep_until(deadline)`. On the timer, `take_due_text` takes the sink lock,
  first `try_recv`s (queued events precede pending text), re-checks the deadline,
  and returns a `TextDelta` with the taken text.
- Choice, Weak: `EventStream` holds the state weakly. Holding the `Arc` would keep
  `tx` alive and the channel would never close when every sink drops (found in
  the prototype; the end-of-stream test covers it). `armed` is a separate `Arc`
  for that reason.
- `TEXT_FLUSH_DELAY` is `pub(crate)` (tests only). `crates/sc-ai/Cargo.toml`
  tokio features gain `"time"` (`sleep_until`).

Tests (`crates/sc-ai/tests/flush.rs`, `mod flush;` added to
`tests/core/mod.rs`; path amendments: that file and `crates/sc-ai/Cargo.toml`).
The stream tests are `#[tokio::test(start_paused = true)]` using `futures::poll!`
on a pinned `recv()` and `tokio::time::advance`: the delay is 100 ms; text is
delivered at 100 ms and not at 99 ms; the deadline runs from the first unflushed
text and later text does not extend it (a at 0, b at 50, pending at 99, `ab` at
100); a flush starts a fresh deadline; 4 KiB flushes at once and leaves no stray
timer; text precedes a non-text event with no time passing; queued events precede
timer text; the stream ends when every sink drops with a deadline armed.

Run-loop test `run_loop_commits_short_text_once_the_clock_reaches_100_ms` is a
plain `#[tokio::test]`. **D9 finding:** the sqlite layer uses real threads with
30-minute deadline timers, and a paused runtime auto-advances whenever it parks,
so any database await under a paused clock advances about 1800 s and fails with
`STO.UNAVAILABLE` (seen in the prototype). The test therefore calls
`tokio::time::pause()` only across steps that never park (emit, advance) and
`resume()` before the first DB await, waiting on the slot's `changed` Notify
(registered before the pause; a stale permit is consumed first). **OPEN:** this
test cannot assert absence at 99 ms through the database; the stream tests own
that assertion. Recommended: accept. Mutation check done: a 90 ms delay fails four
stream tests. The flush tests ran 8 times in a loop, all green.

## 5. Track error-conformance [REQ-SER-0001 family, REQ-RUN-0302]

Design only. Facts: `sc_error::conformance::full_failure()` (sc-error 0.2.3,
feature `conformance`) builds a PROBE-class error with markers: custom message
`custom-message-marker`; hints `occurrence-first-marker`,
`occurrence-second-marker`, row hint `probe-row-hint`; fields null, text, int
(-7123), uint (`u64::MAX`), float (0.1), bool, list, object, typed detail
`typed-marker`; a cause chain `outer-cause-marker` then a nested io error with
`nested-path-marker`, ENOENT, detail `nested-typed-marker` and hint
`nested-hint-marker`.

Test (Rust, generated project): dev-dependency
`sc-error = { workspace = true, features = ["conformance"] }` (the
dev-only feature pattern exists in the template for `sc-storage`), plus
`sc-error-cli` (`write_json`) and, for the HTTP leg, `sc-error-http`
(`response`, `ErrorDocument`). Each rendering of `full_failure()` is serialized
and the test asserts every marker above appears, with typed values preserved
(int, uint, float, bool) and the cause chain in order:

- library value: `serde_json::to_value(ErrorDocument::from(&error))`;
- CLI: `sc_error_cli::write_json` into a `Vec<u8>`;
- HTTP: `sc_error_http::response(&error, &table)` body.

File: `template/crates/<crate>/tests/error_conformance.rs`, in the crate that owns
the CLI and HTTP edges, with the dev-dependency added to that crate's template
manifest and `template/workspace.template.toml` (`sc-error-http` entry is not
present yet and is needed). No timing; a pure function of a fixed value.

**OPEN (Python leg):** the plan names `template/python/**/test_error_conformance*`
but no `template/python` directory exists, so the Python binding leg has no host.
`sc-error-py` 0.2.3 exposes `ScError`, `from_json(text)` and `register(module)`
(host-owned extension, needs an embeddable Python 3.11+ to test). Options: (a)
test it as a Rust `pyo3` test in the crate that embeds it (`sc-script` with the
`python` feature), calling `ScError::from(&error).to_json()` and asserting the
same markers; (b) create `template/python` with a wheel build, which is a new
product surface. Recommended (a), with the plan path amended from
`template/python/**` to that test file. pyr rules.

## 6. Track gen-cron-fixture [D16, D30, REQ-RUN-0357 context]

New fixture `wizard/fixtures/sqlite-cron.json` (commit c660445):

```json
{ "project_name": "widget-cron", "db": "sqlite", "mcp": true,
  "licence": "MIT", "cron": true, "ui": "none" }
```

`cron: true` requires db in {sqlite, sqlite-postgres, sqlite-mysql}, so sqlite is
the smallest valid pairing. The fixture is picked up by the glob-driven tests
(`tests/unit/generation/test_fixtures.py`, `test_schema.py`,
`tests/unit/wizard/test_run_wizard.py`, `test_desktop_edges.py`,
`tests/integration/wizard/test_entry_modes.py`, `test_observability.py`) and the
`.github/workflows/template.yml` matrix over `wizard/fixtures/*.json` (which runs
`just new`, setup, lint full, test). Verified: with jsonschema 4.26.0 on PATH,
`python3 -m unittest tests.unit.generation.test_fixtures
tests.unit.generation.test_schema tests.unit.wizard.test_run_wizard` ran 18 tests,
OK. **Not verified:** `just new` full generation and the generated project's
build and tests (started in the background, had not finished when this design was
written). The dev running the bead must run the template CI matrix entry and cite
it. The template enables the `cron` feature in the daemon default features when
`cron` is true (`template/crates/daemon/Cargo.toml:16`); that is the D16/D30
REQ-RUN-0357 matter and is not decided here.

## 7. Track gen-path [D-none; test-generation finds jsonschema]

Problem: `just test-generation` runs `scripts/run_generation_tests.py`, and
`scripts/new_project.py` `schema_accepts` fails `GEN.TOOL_MISSING` when
`jsonschema` is not importable, although `.sc-lint/venv` holds it. The Justfile
does not activate the venv.

Choice (option B): in `scripts/run_generation_tests.py` add a pure function

```python
def path_with_venv(root: Path, path: str) -> str:
    """Prepend <root>/.sc-lint/venv/{bin|Scripts} when that directory exists.
    Idempotent; returns `path` unchanged when the directory is absent."""
```

and call it in `main()` before `generated_environment(os.environ)`. The Justfile
is unchanged, so it is portable to the `windows-shell` cmd.exe and needs no
sc-lint binary. Rejected option A (`bootstrap.py exec`, as `test-generation-e2e`
uses): it needs the sc-lint binary and `just setup` first.

Test: `tests/unit/ci/test_run_generation_tests_path.py`, loading the script with
`importlib.util.spec_from_file_location` (precedent:
`test_sc_config_py_wheel_recipe.py`). Cases: prepends when the directory exists
(bin on Unix, Scripts on Windows); no-op when absent; idempotent on a second
call. It builds a temp directory; no process or timing. The `("unit","ci")` suite
is discovered by the runner. Path amendment: that test file.

## 8. Choices two developers could make differently

1. `SessionOptions` builder plus `spawn_session_with`, not a new parameter.
2. `terminate` returns `Ok` when the session already ended; failures map to
   `INVOKE.SPAWN_FAILED`, no new code.
3. `forbid(unsafe_code)` to `deny` with one `#[expect]` (OPEN, pyr).
4. Windows `CTRL_BREAK` needs a shared console; compile-checked only (OPEN).
5. `TEXT_FLUSH_DELAY` is `pub(crate)`; `EventStream` holds the sink weakly.
6. The ops-level flush test cannot assert absence at 99 ms (OPEN, accepted).
7. Session id: no version or variant bits; ulid floor `>=1.2`.
8. `PermissionMode` is not on `ProfileView`.
9. The grandchild test is Unix only and has no cancel variant; T2 does not
   assert the grandchild.
10. gen-path is fixed in the script, not the Justfile.
11. Python conformance leg has no host (OPEN, section 5).
12. Export `PermissionMode`, the id helper, ClaudeAdapter and PiAdapter now (o-4; ai-facade removed).

## 9. plan.toml path amendments (summary)

- invoke-line-limit: `crates/sc-invoke/Cargo.toml`, `src/process.rs`,
  `src/lib.rs`, `Cargo.lock`, `docs/api/sc-invoke.txt`.
- invoke-grandchild: `crates/sc-invoke/tests/support/tree.rs`.
- ai-flush: `crates/sc-ai/Cargo.toml`, `crates/sc-ai/tests/core/mod.rs`.
- ai-session-core: `crates/sc-ai/src/lib.rs`, `src/sse.rs`, `tests/core/**`,
  `tests/codex/mod.rs`, `tests/ollama/mod.rs`, `boundaries/sc-ai/sc-ai.toml`,
  `docs/api/sc-ai.txt`, `template/crates/daemon/tests/support/ai.rs`.
- gen-path: `tests/unit/ci/test_run_generation_tests_path.py`.
- error-conformance: per section 5 (Python path pending the ruling).
