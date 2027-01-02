> Hardening STEP3-R2: approval kinds follow D43; Claude Auto is bypassPermissions (D35); version from init (D34); pi fixtures are recorded from the real binary against a scripted local model (o-9; no live model); the pi session directory is created by the first start_run spawn, open does no I/O.

# Phase O wave 2 design: Claude Code, pi and Codex approval mode

Tracks: `ai-claude`, `ai-pi`, `ai-codex-mode`. Wave 1 supplies `PermissionMode`, the ULID-UUID
session-id helper, the caller line limit on `sc_invoke::Session`, `Session::terminate`, and the
100 ms time flush. Records: REQ-AI-0036 (permission mode), 0037 (session ids), 0038 (Claude
adapter), 0039 (pi adapter), 0040 (Claude sign-in check), 0041 (minimum version and recorded
transcripts), 0034 (doctor), 0012/0013/0017 (adapter contract). Decisions D28 and D29 are final.

Prototype: branch `scratch/phase-o-wave-2-proto`, commit `f76eff7693b84fb4d909e1f75d28fcc76a83c1bb`
(worktree `sc-runtime-worktrees/scratch/phase-o-wave-2`). It builds with
`cargo clippy --all-targets -- -D warnings` clean, `cargo test -p sc-ai` 62 passed, and
`scripts/check_ai_process_boundary.py` PASS. It proves the pure parts only: the two mappers, both
argument vectors, the Codex policy params. The adapters, actors and `check()` are designed here
and not prototyped.

## 1. Verified CLI facts

Evidence is the exact command, version and observation. Private values (account email, org id and
name, temp paths) are redacted. All runs used `--model haiku` and an isolated temp cwd.

### 1.1 Claude Code 2.1.358 (`claude --version` prints `2.1.358 (Claude Code)`, about 0.05 s)

| Fact | Evidence |
|---|---|
| `--session-id` takes any UUID-shaped value, including ULID-derived bits with non-RFC version and variant | `claude -p --input-format stream-json --output-format stream-json --verbose --session-id 01a2d384-0f07-0f95-01ac-77c77b03be7f ...` ran; `session_id` echoed in `init` and `result`. Version-6 shaped `01a2d384-0f07-6595-81ac-77c77b03be7f` also ran. |
| Reusing an id fails before any stdout | stderr `Error: Session ID ... is already in use.`, exit 1 |
| `--resume <id>` works with those ids, also after SIGTERM | `resume.jsonl`, `resume-term.jsonl` recordings |
| `--resume` of an unknown id | stdout `{"type":"result","subtype":"error_during_execution","is_error":true,"errors":["No conversation found with session ID: ..."],"startup_failure_reason":"resume_target_not_found"}`, exit 1 |
| No output until the first user message; `init` comes after it. Closing stdin with no message exits 0 | observed |
| Two user messages in one process work; the second is answered from context | observed |
| Input line | `{"type":"user","message":{"role":"user","content":"<text>"}}` |
| Ask | `--permission-mode default --permission-prompt-tool stdio`; `init.permissionMode` is `default` |
| Auto | `--permission-mode auto` on `claude-haiku-5-5`; `init.permissionMode` is `auto`; no `control_request`; the Write ran. `--help` lists `acceptEdits, auto, bypassPermissions, manual, dontAsk, plan` (docs add `default`). |
| Auto needs a supported model and otherwise starts in Manual (no more permissive fallback since 2.1.323) | changelog, docs; so the adapter compares `init.permissionMode` with the requested mode |
| SIGTERM to the process group with a pending `can_use_tool` | exit 143, no `result` line |
| Closing stdin with a pending `can_use_tool` | claude reports AbortError to the model, the run continues to `result` (success, exit 0), the tool fails. So send deny first. |
| `claude auth status` signed in | JSON, exit 0, has `loggedIn:true`, `authMethod`. Output is multi-line pretty JSON (account fields redacted here). |
| signed out (`CLAUDE_CONFIG_DIR` empty) | `loggedIn:false`, `authMethod:"none"`, exit 1 |
| fake `ANTHROPIC_API_KEY` | `loggedIn:true`, `authMethod:"api_key"`, exit 0: the key is not validated |
| macOS login needs `USER` in the env | `env -i HOME PATH claude auth status` reports not logged in; adding `USER` fixes it; `LOGNAME`, `TMPDIR`, `SHELL`, `XPC_SERVICE_NAME`, `SSH_AUTH_SOCK` do not |
| Runtime auth failure (fake key, empty config dir) | `init.apiKeySource:"ANTHROPIC_API_KEY"`, a synthetic assistant message, then `result` with `is_error:true`, `subtype:"success"`, `terminal_reason:"api_error"`, `api_error_status:401`, `api_error_type:"authentication_error"`, exit 1 |

`can_use_tool` control request, verbatim from `tests/claude/fixtures/ask-allow.jsonl` (paths scrubbed):

```json
{"type":"control_request","request_id":"48b5e3f7-2952-4b90-b6f8-9920c4b538fa","request":{"subtype":"can_use_tool","tool_name":"Write","display_name":"Write","input":{"file_path":"/work/note.txt","content":"hi"},"description":"note.txt","permission_suggestions":[{"type":"setMode","mode":"acceptEdits","destination":"session"}],"tool_use_id":"toolu_01YGh88tb65KM9fHoAc6zQGX"}}
```

It arrives after the `assistant` line holding the `tool_use` block and before the tool_result
`user` line. Replies, both verified to take effect:

```json
{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{"behavior":"allow","updatedInput":<original input>}}}
{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{"behavior":"deny","message":"denied by sc-ai test"}}}
```

Deny gives a tool_result with `is_error:true` and the message as content; the file is not created and
`result.permission_denials` lists the call. A Bash `echo` was allowed without prompting by the
user's own settings, so tests and probes use the Write tool to force a prompt.

Docs-only (not observed): `system/api_retry` carries `attempt`, `max_retries`, `retry_delay_ms`,
`error_status` and `error`, where `error` may be `authentication_failed`. Source: code.claude.com
headless docs.

Minimum version evidence (CHANGELOG at `raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md`):
`claude auth status` 2.1.41, `--include-partial-messages` 1.0.109, `--permission-mode auto` without
permissive fallback 2.1.323, `--permission-prompt-tool` fixes 2.1.206 and 2.1.285.
Only 2.1.358 was run. `MIN_CLAUDE_VERSION` is 2.1.358 (D31 C6 ruling; 2.1.323 was changelog-derived and is superseded).

### 1.2 pi / pi_agent_rust: RPC capture provenance

The initial design was derived from the published `pi_agent_rust` 0.9.0 source. For o-9,
`cargo +nightly install --locked --version 0.9.0 --root /private/tmp/runt-pi-090 pi_agent_rust`
installed the binary; `pi --version` reported `pi 0.9.0`. The committed fixtures contain its real
RPC output with an OpenAI-compatible model scripted through a local endpoint. No live model was used.
The source-based details below come from `src/rpc.rs`, `approval.rs`, `ask.rs`, `agent.rs`,
`model.rs`, `cli.rs`, `main.rs`, and `CHANGELOG.md` of version 0.9.0.

| Fact (source 0.9.0) | Detail |
|---|---|
| Version | `pi --version` prints `pi {CARGO_PKG_VERSION} ({sha} {timestamp})` |
| RPC | `pi --mode rpc` (alias `--rpc`); one JSON object per line both ways; closing stdin drains in-flight work |
| Approval flags | `--approval-mode always-ask\|write\|yolo` (default always-ask), `--yolo` alias `--auto-approve` |
| Sessions | `--session <path>` is a session FILE path; a missing path creates a session. No `--session-id` flag. pi's own `header.id` is a v4 UUID and cannot be set. `--session-dir`, `--no-session`, `--session-workdir` exist. |
| Commands | `prompt{message}`, `abort`, `get_state`, `set_output_mode{full\|compact}`, `ask_response`, others |
| Responses | `{"type":"response","id"?,"command","success":bool,"data"?,"error"?}` |
| `get_state.data` | `model, thinkingLevel, isStreaming, isCompacting, sessionFile, sessionId, messageCount, pendingMessageCount, outputMode, ...` |
| Events | `agent_start`, `agent_end{sessionId,messages,error?}`, `message_update{message,assistantMessageEvent}`, `tool_execution_start{toolCallId,toolName,args}`, `tool_execution_end{toolCallId,toolName,result:{content:[{type:"text",text}],isError},isError}`, `auto_retry_*`, `auto_compaction_*` |
| `assistantMessageEvent` | `text_delta{contentIndex,delta,partial}`, `thinking_*`, `toolcall_*`, `done{reason}`, `error` |
| Startup failure | `{"type":"error","phase":"startup"\|"run","code":...,"message":...,"exit_code":N}` |

Approval prompt in RPC mode (D8 answer: pi RPC does expose one, so Ask is supported). It is an
`ask_request` event:

```json
{"type":"ask_request","id":"<id>","questions":[{"id":"approval:<uuid>","question":"Allow the `<tool>` tool to run?\n<preview>","header":"approval","options":[{"label":"Allow","description":"Run this tool call"},{"label":"Deny","description":"Reject this tool call"}],"multi":false}],"timeoutMs":300000}
```

The preview is `$ <command>` for bash-style calls, else pretty JSON cut at 700 characters. Reply:
`{"type":"ask_response","requestId":"<id>","answers":[{"questionId":"approval:<uuid>","selected":["Allow"]}]}`;
`Deny`, free text, dismissal and timeout all deny. `{"type":"ask_response","requestId":"<id>","dismissed":true}`
dismisses. An `ask_request_cancelled{id}` event exists. Approval cards shipped in v0.5.0 (changelog
gh #196 and #198).

The capture exercised RPC state, prompt, text, bash tool start/end, approval allow/deny, abort,
and a new session file in RPC mode. A live model, workspace-trust prompts, and approval text for
tools other than bash remain unverified.

### 1.3 Codex CLI 0.180.0

| Fact | Evidence |
|---|---|
| `thread/start` takes no client thread id | `codex app-server generate-json-schema`: `ThreadStartParams` has approvalPolicy, approvalsReviewer, baseInstructions, config, cwd, developerInstructions, ephemeral, model, modelProvider, personality, sandbox, serviceName, serviceTier, sessionStartSource, threadSource. A live `thread/start` with `threadId` or `id` ignored it: the returned id differed. |
| `thread/resume` requires `threadId`, also accepts approvalPolicy, sandbox | schema; live resume with `never` + `workspace-write` kept the id and reported `never`, `workspaceWrite` |
| Codex thread ids are UUIDv7 already (start time in the id) | e.g. `01a2d387-6597-7113-8456-...` |
| Approval policy values | `untrusted`, `on-request`, `never`, `granular{...}`. `auto` is rejected: error -32600 "unknown variant `auto`, expected one of `untrusted`, `on-request`, `granular`, `never`" |
| Sandbox values | `read-only`, `workspace-write`, `danger-full-access` |
| Defaults come from user config | with no policy sent, this machine reported `on-request` and `readOnly` |
| `never` + `workspace-write` | file written, no server request |
| `on-request` + default sandbox | server sent `item/commandExecution/requestApproval` |
| `initialize` `userAgent` | `<clientname>/0.180.0 (...)`: the version is parseable there |

## 2. Cross-track decisions (W1..W10)

- W1. No new Cargo feature and no new dependency. `claude` and `pi` are plain private modules of
  `sc-ai`. The plan's "(claude feature only)" path and D20's template feature edits become no-ops;
  the CI `ai-features` matrix (`.github/workflows/crates.yml`, in no track's paths) needs no row.
  If the owner wants features, that file must join a track. See C1.
- W2. Module scaffold: `lib.rs` is owned by ai-facade (wave 3), but `mod claude;` and `mod pi;` must
  exist in wave 2. The first ai-claude commit adds both `mod` lines with
  `#[cfg_attr(not(test), expect(dead_code, reason = "wired by ai-facade in wave 3 (D13)"))]`; wave 3
  removes the attribute. Without it `clippy -D warnings` fails on unused items.
- W3. Only one file per adapter calls `sc_invoke::spawn_session` (`child.rs`), so the wave-1 line
  limit and `terminate` signatures are absorbed in one place. Line limit constant
  `CLAUDE_LINE_LIMIT = 8 MiB` and `PI_LINE_LIMIT = 8 MiB` (documented magic values, M-DOCUMENTED-MAGIC):
  pi `message_update` frames carry a cumulative `partial`; Claude `assistant` lines hold whole tool
  inputs. pi mode stays `full`; `set_output_mode` is not used.
- W4. The process-boundary lint (`scripts/check_ai_process_boundary.py`) regex-forbids the tokens
  `tokio::process`, `std::process` and `Command::new` anywhere in `crates/sc-ai/src`, comments
  included. Use `spawn_session` only, and never write those tokens in docs.
- W5. The 1000 production-line file limit and the function-length lint apply: each adapter is split
  into `mod.rs`, `argv.rs`, `map.rs`, `child.rs`, `actor.rs` (and `auth.rs` for Claude).
- W6. `cwd` for every child (including `auth status` and `--version`) is `Profile::effective_cwd()`.
  `spawn_session` requires an absolute existing cwd, so an absent workspace is `WORKSPACE_REFUSED`
  (same as Codex).
- W7. `ProcessInvoker` is not used for `claude auth status`: it demands each stdout line be a JSON
  object (the output is pretty multi-line JSON) and drops stdout on non-zero exit. Run it through
  `spawn_session`: read lines to EOF, join, parse, then `wait()` for the exit status.
- W8. Env: the profile `env_passthrough` for Claude must include `HOME`, `USER` (macOS login lookup)
  and `ANTHROPIC_API_KEY`; for pi, `HOME` plus the provider key variables the operator names. The
  wave 3 template config carries these. The adapter reads only `binding.env`.
- W9. Tests are deterministic: pure mapper replay of recorded transcripts plus a Python fake child
  for argv and process behaviour. The fake child blocks on stdin reads and emits scripted lines, as
  `tests/codex/child.py` does. No sleeps, no timing, `hexide_testing::HangGuard` on async tests.
  No change to `boundaries/sc-ai/sc-ai.toml` `allowed_test_double_paths` (the Codex precedent is
  not listed either).
- W10. Wave 1 adds `Profile.permission: PermissionMode` with `#[serde(default)]` (default Ask). Every
  `Profile` literal breaks. The prototype patched `tests/core/codex.rs`, `tests/core/mod.rs`,
  `tests/ollama/mod.rs`, `tests/codex/mod.rs` (two sites), `src/sse.rs`, and
  `template/crates/daemon/tests/support/ai.rs:32`. The last path is in no wave-1 track: C2.

## 3. Track ai-claude (REQ-AI-0038, 0040, 0041, 0036, 0037)

### 3.1 Module layout

```
crates/sc-ai/src/claude/
  mod.rs     ClaudeAdapter, ClaudeHandle (pub), MIN_CLAUDE_VERSION, tests include
  argv.rs    spawn_args, SessionFlag, expected_init_mode           (prototyped)
  map.rs     Mapper, Step, user_message                            (prototyped)
  auth.rs    parse_auth_status, parse_version, version_at_least   (designed)
  child.rs   the only spawn_session caller; Child {send, next, terminate, wait}
  actor.rs   tokio actor: command channel, cancel token, select!
crates/sc-ai/tests/claude/
  mod.rs  child.py  fixtures/{ask-allow,ask-deny,auth-failure}.jsonl
```

`crates/sc-ai/src/error.rs` gains `CLAUDE_UNAUTHENTICATED` (wire `AI.CLAUDE_UNAUTHENTICATED`, class
UNAUTHENTICATED), prototyped. This file is in the ai-claude paths or must be added: C3.

### 3.2 Pub items

```rust
/// Lowest Claude Code release this adapter supports (REQ-AI-0041).
pub const MIN_CLAUDE_VERSION: (u32, u32, u32) = (2, 1, 358); // D31 C6

/// Claude Code backend adapter (REQ-AI-0038).
pub struct ClaudeAdapter;

#[async_trait]
impl AiAdapter for ClaudeAdapter {
    /// Rejects a profile without an absolute existing workspace.
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error>;
    /// approvals: true, interrupt: true, resume: true (REQ-AI-0012).
    fn capabilities(&self) -> Capabilities;
    /// REQ-AI-0040 and REQ-AI-0041: version then sign-in, both via spawn_session.
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error>;
    /// No I/O. Returns the stored ref, or a new ULID-UUID from the wave-1 helper (REQ-AI-0037).
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error>;
}

/// Live session. Spawns lazily on the first run.
pub struct ClaudeHandle { /* private */ }
#[async_trait]
impl AiSessionHandle for ClaudeHandle {
    async fn start_run(&mut self, run: RunStart, sink: EventSink) -> Result<(), Error>;
    async fn interrupt(&mut self, run: RunId) -> Result<(), Error>;
    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error>;
    async fn close(&mut self) -> Result<(), Error>;
}
```

Pure items (pub(crate), prototyped in `claude/argv.rs` and `claude/map.rs`):

```rust
pub(crate) enum SessionFlag<'a> { New(&'a str), Resume(&'a str) }
pub(crate) fn spawn_args(model: Option<&str>, session: SessionFlag<'_>, mode: PermissionMode) -> Vec<String>;
pub(crate) fn expected_init_mode(mode: PermissionMode) -> &'static str; // Ask "default", Auto "auto"

pub(crate) enum Step { Event(BackendEvent), RetryAsNew }
pub(crate) struct Mapper { /* mode, started tool ids, pending requests, interrupted */ }
impl Mapper {
    pub(crate) fn new(mode: PermissionMode) -> Self;
    pub(crate) fn line(&mut self, raw: &str) -> Vec<Step>;
    pub(crate) fn decide(&mut self, r: &ApprovalResolution) -> Option<String>; // control_response line
    pub(crate) fn drain_deny(&mut self) -> Vec<String>;                        // deny all pending
    pub(crate) fn mark_interrupted(&mut self);
    pub(crate) fn exit_without_result(&self) -> RunOutcome;
}
pub(crate) fn user_message(text: &str) -> String;

// auth.rs (designed)
pub(crate) fn parse_auth_status(stdout: &str, exit_ok: bool) -> AuthState; // enum {SignedIn, SignedOut, Unreadable}
pub(crate) fn parse_version(stdout: &str) -> Option<(u32, u32, u32)>;      // "2.1.358 (Claude Code)"
pub(crate) fn version_at_least(found: (u32, u32, u32), min: (u32, u32, u32)) -> bool;
```

Each pub item is bounded by the records: `ClaudeAdapter` and `ClaudeHandle` satisfy 0038 MUST 1-6;
`check` satisfies 0040 and 0041; `open`'s ref choice satisfies 0037; the `Mapper` satisfies the
0038 approval MUST and the 0041 transcript MUST.

### 3.3 Exact argument vector (order fixed, prototype test `spawn_argument_vectors_are_exact`)

```
<program> <launch.args...> -p --input-format stream-json --output-format stream-json --verbose
  --include-partial-messages [--model <M>] (--session-id <ID> | --resume <ID>)
  (--permission-mode default --permission-prompt-tool stdio | --permission-mode bypassPermissions)   # D35
```

`<program>` is `launch.program` or `claude`; operator `launch.args` come first and are verbatim, so
a fake child sits in `program` and `args`. Only flags ANC-002 v3 names are used.
Other invocations: `<program> auth status` and `<program> --version`, same cwd, same env.

### 3.4 Lifecycle and order (one choice per question)

1. `open`: no I/O. `native_ref` is the stored ref, else a fresh ULID-UUID. It becomes
   `Opened.native_ref`.
2. `start_run` does, in this order: (a) `claude auth status`. Exit 0 with `loggedIn:true` passes. Exit 1 or
   `loggedIn:false` returns `Failed{CLAUDE_UNAUTHENTICATED}`. Spawn failure, exit 2 or more, or
   unreadable output returns `BACKEND_UNAVAILABLE("claude")`. About 0.15 s per run; accepted.
   (b) Spawn if no child is live. (c) Send `user_message`.
   Because `ops.rs` turns a `start_run` error into `RunOutcome::Failed{code}` and drops the
   handle, no run is left Running.
3. Session flag: first spawn of an id created by this adapter uses `--session-id`; every later
   spawn of that handle, and every `open` with a stored ref, uses `--resume`. If any line yields
   `Step::RetryAsNew` (`resume_target_not_found`), terminate, respawn once with `--session-id <same id>`
   and resend the input: nothing was persisted, so nothing is lost. One retry only.
4. Interrupt: `Session::terminate` (SIGTERM to the group); never `kill`. The child exits 143 with no
   result, so the actor emits `Finished(Interrupted)` (via `mark_interrupted`) and clears the child.
   The next `start_run` respawns with `--resume`. Pending approvals are answered deny first.
5. Close: `drain_deny` lines, then close stdin via `wait()`.
6. Unexpected exit with no `result` and no interrupt: `RunOutcome::Unknown`. Never re-dispatched.
7. Mode check: the `init` line's `permissionMode` must equal `expected_init_mode`; otherwise the
   run ends `Failed{BACKEND_UNAVAILABLE}` and the child is terminated. This protects Auto from a
   silent fall back to Manual on an unsupported model.
8. `check()`: `auth status` only, as in 2(a). Version (D34): the init line's `claude_code_version`
   is compared with `MIN_CLAUDE_VERSION` (2.1.358); below or missing ends the run with
   `AI.BACKEND_VERSION_UNSUPPORTED` (D45). Doctor cannot report a too-old Claude before a run (D44).
9. `decide`: `Approve` sends `allow` with the original `updatedInput`; `Decline` sends `deny` with
   message `declined by sc-ai`. `native_request` is claude's `request_id`. An unknown or
   already-answered id is ignored (`decide` returns `None`).
10. Subagent lines (`parent_tool_use_id` not null), `control_cancel_request`, and any unknown
    `control_request` subtype are ignored and never answered. `control_cancel_request` is not in ANC-002.

### 3.5 Mapping table (observed unless marked docs)

| Claude line | Result |
|---|---|
| `system/init` | check `permissionMode`; mismatch gives `Finished(Failed{BACKEND_UNAVAILABLE})` |
| `system/api_retry` with `error:"authentication_failed"` (docs) | `Finished(Failed{CLAUDE_UNAUTHENTICATED})`, terminate child |
| other `system` (hook_*, status, thinking_tokens), `rate_limit_event` | ignored |
| `stream_event` `content_block_delta` with `text_delta` | `TextDelta{text}` |
| `stream_event` other (thinking, `input_json_delta`, start/stop) | ignored |
| `assistant` with `tool_use` block | `ToolStarted{tool_id:id, name, input:bounded(compact JSON)}`, once per id (the `content_block_start` carries an empty input, so it is not used) |
| `assistant` text block | ignored (text came from deltas) |
| `control_request` `can_use_tool` | `ApprovalRequested{native_request:request_id, kind, summary}`; input kept for the reply |
| `user` `tool_result` | `ToolFinished{tool_id:tool_use_id, ok:!is_error, output:bounded(content)}` |
| `result` `is_error:false` | `Finished(Completed)` |
| `result` `is_error` with `api_error_status` 401 or `api_error_type` `authentication_error` | `Finished(Failed{CLAUDE_UNAUTHENTICATED})` |
| `result` `is_error` while interrupted | `Finished(Interrupted)` |
| other `result` `is_error` | `Finished(Failed{BACKEND_UNAVAILABLE})` |
| `result` with `startup_failure_reason:"resume_target_not_found"` | `RetryAsNew` (no event) |
| child exit without `result` | `Unknown`, or `Interrupted` if the adapter terminated it |

Approval kind: `Write`, `Edit`, `MultiEdit`, `NotebookEdit` are `FileChange`; every other tool is
`Command` (C4 asks whether an `Other` kind is wanted). Summary is `"<tool>: <text>"` where text is
`command` for Bash, otherwise the first present of `file_path`, `pattern`, `url`, `query`, otherwise
compact JSON; all bounded to `MAX_TEXT_BYTES`.

### 3.6 Tests (REQ-AI-0041)

- Pure replay (prototyped, 10 tests): `ask-allow.jsonl` and `ask-deny.jsonl` are recorded from claude
  2.1.358 (trimmed: init capability lists, usage blocks, rate-limit and hook lines dropped;
  `/work` substituted for the temp cwd; session ids kept); `auth-failure.jsonl` is recorded from the
  fake-key run. Asserts the exact event sequence, allow and deny reply JSON, drain-deny, init-mode
  mismatch, resume-not-found retry, subagent and unknown lines ignored, exit classification.
- Fake child (`tests/claude/child.py`, designed, not prototyped): asserts argv equals the vector above;
  answers `auth status` with exit 0 and exit 1 variants and `--version` with a scripted string;
  for a run it blocks reading one stdin line, then prints a fixture transcript. Approvals are
  synchronised by blocking on the `control_response` line, not on time. Cases: ask allow, ask deny,
  terminate gives no result (child reads until SIGTERM, exits 143; the actor must emit Interrupted),
  resume-not-found retry with `--session-id`, child exits early (Unknown), unauthenticated run
  starts no child.
- A recording helper is not a product: fixtures are committed files; re-recording is manual and
  documented in the test module header.

## 4. Track ai-pi (REQ-AI-0039, 0041, 0036, 0037)

### 4.1 Module layout

```
crates/sc-ai/src/pi/
  mod.rs   PiAdapter, PiHandle (pub), MIN_PI_VERSION, tests include
  argv.rs  spawn_args                                   (prototyped)
  map.rs   Mapper, Step, prompt, abort                  (prototyped)
  state.rs parse_get_state, parse_version               (designed)
  child.rs the only spawn_session caller
  actor.rs actor
crates/sc-ai/tests/pi/  mod.rs  child.py  fixtures/{allow,deny,abort,large}.jsonl (recorded RPC)
```

### 4.2 Pub items

```rust
/// Lowest pi release supported. Only 0.9.0 was read (C6).
pub const MIN_PI_VERSION: (u32, u32, u32) = (0, 9, 0);

pub struct PiAdapter;
#[async_trait]
impl AiAdapter for PiAdapter {
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error>;   // needs workspace
    fn capabilities(&self) -> Capabilities;                               // approvals, interrupt, resume
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error>;
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error>;
}
pub struct PiHandle { /* private */ }
// AiSessionHandle: start_run, interrupt (RPC abort), decide (ask_response), close.

pub(crate) fn spawn_args(model: Option<&str>, session_file: &str, mode: PermissionMode) -> Vec<String>;
pub(crate) enum Step { Event(BackendEvent), Reply(String) }
pub(crate) struct Mapper { /* pending ask ids, interrupted */ }
impl Mapper { line, decide, mark_interrupted }   // Default-constructible
pub(crate) fn prompt(text: &str) -> String;
pub(crate) fn abort() -> String;
```

### 4.3 Exact argument vector (prototype test `spawn_argument_vectors_and_command_lines_are_exact`)

```
<program> <launch.args...> --mode rpc --approval-mode (always-ask | yolo) --session <ABS_FILE> [--model <M>]
```

`<ABS_FILE>` is `<workspace>/.sc/pi-sessions/<native_ref>.jsonl`; `native_ref` is the ULID-UUID from
the wave-1 helper and is the only identity sc-ai keeps. The same command line is used for new and
resumed sessions (pi creates a missing file). Ask maps to `always-ask`, Auto to `yolo`.
`.sc/pi-sessions/` is created by `open`'s first spawn: C5.

### 4.4 Lifecycle

1. `open`: no I/O; returns the stored ref or a new ULID-UUID.
2. `start_run`: spawn if no child, send `prompt{message}`.
3. `interrupt`: send `abort`, `mark_interrupted`; the next `agent_end` ends the run as Interrupted.
   No signal is used.
4. `decide`: send the `ask_response` line from `Mapper::decide`.
5. `close`: dismiss pending asks, then close stdin (pi drains in-flight work).
6. A non-approval `ask_request` (a model question) is answered `dismissed:true` at once; sc-ai has
   no question-answer surface. The reply is a `Step::Reply`, written by the actor.
7. `check()`: `pi --version` (`>= MIN_PI_VERSION`) then spawn `pi --mode rpc`, send `get_state`,
   require a `response` with `command:"get_state"` and `success:true`, and close stdin. Spawn
   failure or a `{"type":"error"}` frame returns `BACKEND_UNAVAILABLE("pi")`.
8. Unexpected exit with no `agent_end`: `Unknown`.

### 4.5 Mapping table (source-derived design; recorded RPC cases replayed)

| pi frame | Result |
|---|---|
| `message_update`, `assistantMessageEvent.type == "text_delta"` | `TextDelta{delta}` |
| `message_update` other (thinking, toolcall, start, done) | ignored |
| `tool_execution_start` | `ToolStarted{toolCallId, toolName, bounded(args JSON)}` |
| `tool_execution_update` | ignored |
| `tool_execution_end` | `ToolFinished{toolCallId, ok:!isError, bounded(joined text blocks)}` |
| `ask_request`, first question id starts `approval:` | `ApprovalRequested{native_request:id, kind, summary:bounded(question text)}` |
| `ask_request`, any other question | `Reply(ask_response dismissed)` |
| `ask_request_cancelled` | the pending entry is dropped; nothing is sent (designed, add to `Mapper`) |
| `agent_end` while interrupted | `Finished(Interrupted)` |
| `agent_end` with `error` set | `Finished(Failed{BACKEND_UNAVAILABLE})` |
| `agent_end` otherwise | `Finished(Completed)` |
| `{"type":"error"}` frame or exit without `agent_end` | `Failed{BACKEND_UNAVAILABLE}` for an error frame, else `Unknown` |
| `response` frames, `agent_start`, `turn_*`, `message_start/end`, `auto_*` | ignored |

`kind` is `FileChange` when the tool name inside the backticks of "Allow the `<tool>` tool to run?" is
`write`, `edit`, `multi_edit` or `notebook_edit`, else `Command`. Tool-name spelling is unverified.
A stop reason of `error` on the last message with no `error` field is not handled: C7.

### 4.6 Tests

The `fixtures/{allow,deny,abort,large}.jsonl` files contain real pi_agent_rust 0.9.0 RPC
output. The upstream model was scripted via a local endpoint; no live model was used. Each file
starts with a provenance header followed by the captured RPC frames. The fake child
(`tests/pi/child.py`) replays those frames and coordinates on stdin for `prompt`, `ask_response`,
and `abort`; it also checks argv and supplies version responses. Tests cover state, text, tool
start/end and truncation, allow/deny, Auto approval, session reuse, and interruption.

## 5. Track ai-codex-mode (REQ-AI-0036, 0037)

`crates/sc-ai/src/codex/mod.rs` only. Prototyped.

```rust
/// Adds approvalPolicy (and sandbox for Auto) to thread/start and thread/resume params.
fn approval_params(mode: PermissionMode, params: &mut serde_json::Value) {
    let (policy, sandbox) = match mode {
        PermissionMode::Ask => ("on-request", None),
        PermissionMode::Auto => ("never", Some("workspace-write")),
    };
    params["approvalPolicy"] = policy.into();
    if let Some(sandbox) = sandbox { params["sandbox"] = sandbox.into(); }
}
```

- Ask names `on-request` explicitly; leaving it unset would let user config choose `never` and
  silence approvals. Auto sends `never` with `workspace-write` (C8). It is applied on both start and
  resume, because Codex applies it per thread load.
- Thread id (REQ-AI-0037 third MUST): Codex rejects a client-chosen id, so keep the id it returns.
  Codex ids are already UUIDv7 and carry the start time. Record this finding on the bead.
- `MIN_CODEX_VERSION = (0, 180, 0)`, parsed from the `initialize` response `userAgent`
  (`<client>/0.180.0 (...)`) inside the existing probe in `check()`. The only verified version.
- Test: `tests/codex/child.py` asserts `approvalPolicy == "on-request"` and no `sandbox` by default,
  and `never` plus `workspace-write` when started with `--auto`. The new test
  `permission_mode_selects_the_native_approval_policy` runs Auto; every existing test runs Ask.
  The existing child is the transcript-replay evidence for D12.

## 6. Requirement coverage

| Record | Where |
|---|---|
| 0036 mode per adapter | 3.3, 3.4(7), 4.3, 5 |
| 0037 ids carry time | 3.4(1), 4.3, 5 (Codex keeps its UUIDv7) |
| 0038 Claude adapter | 3.2 to 3.5 |
| 0039 pi adapter | 4.2 to 4.5 |
| 0040 sign-in check | 3.4(2), 3.4(8), W7 |
| 0041 min version, transcripts | 3.2, 3.6, 4.6, 5 |
| 0034 doctor | `check()` of each adapter |

## 7. Open choices for the architect

- C1. Features: W1 recommends none. If kept, add a CI matrix row in a path no track owns.
- C2. `template/crates/daemon/tests/support/ai.rs:32` needs `permission: Default::default()`; it is in
  no wave-1 track.
- C3. `crates/sc-ai/src/error.rs` must be in ai-claude paths (for `CLAUDE_UNAUTHENTICATED`), or wave 1
  must add the code.
- C4. Does `ApprovalKind` need an `Other` variant? Today only `Command` and `FileChange`.
- C5. pi session directory `<workspace>/.sc/pi-sessions/`. Alternatives: a profile field.
- C6. Minimum versions (superseded by D31 C6: claude 2.1.358): claude 2.1.323 (changelog-derived, 2.1.358 run); pi 0.9.0 (source read;
  0.5.0 if approval cards are enough); codex 0.180.0.
- C7. pi stop reason `error` without an `error` field: treat as Failed (proposed) or Completed.
- C8. Auto for Claude is `--permission-mode bypassPermissions` (D35, supersedes the earlier choice of
  `auto`; o-8 records a real 2.1.358 session to verify it; the init mode check expects `bypassPermissions`). Auto for Codex
  is `never` + `workspace-write` (chosen, verified); the alternative is `danger-full-access`.
- C9. Signature assumptions for wave 1: `Session::terminate(&self) -> io::Result<()>` and a line limit
  given at spawn. Only `child.rs` changes if they differ.

## 8. Unverified

- pi against a live upstream model, workspace-trust prompts, and approval text for tools other than bash.
- Claude on any version other than 2.1.358; the 2.1.323 minimum.
- `api_retry` `authentication_failed` (docs only).
- Codex on any version other than 0.180.0.
- `bypassPermissions`; Windows behaviour of terminate and auth.
- The status of non-pi fake-child tests, actors and `check()` functions should be checked against their tracks.
- Claude `--permission-mode default` behaviour on user settings other than this machine's.
