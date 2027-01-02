# Phase O wave 3 design: facade, template backends, upgrade guide, live-run evidence

Hardening STEP1-R3: the ai-facade track is removed. Section 1.1-1.3 and 1.5 belong to o-4
(ai-session-core, wave 1); section 1.4 README paragraphs to o-8 (Claude) and o-9 (pi); section 4
live runs to o-12 (template-ai-backends). Tracks here: `template-ai-backends` (o-12, after o-8, o-9,
o-10) and `docs-upgrade-o` (o-13, after o-4); the sprint beads are authoritative. Wave 1 (Profile.permission,
PermissionMode, session-id helper, line limit, flush) and wave 2 (ClaudeAdapter, PiAdapter, Codex
approval policy) are inputs. Decisions D13, D18, D19, D20 (void, D31 C1), D28-D31 bind.
Evidence base: origin/develop c600f85, origin/scratch/phase-o-wave-1-proto 3402cf2,
origin/scratch/phase-o-wave-2-proto f76eff7, wave-2.md, origin/fix/run-40ra.

Prototype: none. Reason: `ClaudeAdapter` and `PiAdapter` exist at no pushed commit (wave-2's
prototype holds the pure mappers only), so the registration lines cannot compile yet, and a
stand-in adapter would prove nothing about the real seam. Everything below is written against
signatures already fixed by wave-2.md section 3.2 and 4.2 and against the develop code read for this
design. The one piece that could be proved now (Liquid-safe README JSON) is made safe by rule R5.

## 0. Records and anchors

| Record | Where it lands in this wave |
|---|---|
| REQ-RUN-0381 | 1.3: manifest facade equals the exported items |
| REQ-RUN-0716, 0717 | 2.6: ai=false generation tests |
| REQ-RUN-0719 | 2.1: the daemon serves the new backends through the same operations; no new route |
| REQ-RUN-0720 | 2.2: default profiles stay empty so `ai.profiles_configured` keeps its warning |
| REQ-RUN-0724 | 2.4: `--ai-profile-permission` |
| REQ-RUN-0727 | 3: the guide keeps its `extend` section; this wave adds no extend change |
| REQ-AI-0036 | 2.2, 2.4 (mode per profile, default ask) |
| ANC-001, 004, 007 | 2.1, 2.2 |

## 1. Facade content (superseded track; owned by o-4, README by o-8/o-9)

### 1.1 `crates/sc-ai/src/lib.rs`: final state

```rust
mod adapter;
mod claude;          // wave 2 added #[cfg_attr(not(test), expect(dead_code, ...))]: delete it (W2, wave-2.md)
mod codex;
pub mod error;
#[cfg(any(test, feature = "test-util"))]
mod fixture;
mod model;
#[cfg(feature = "ollama")]
mod ollama;
mod ops;
mod pi;              // same: delete the cfg_attr
mod profile;
mod session_id;
mod sse;
mod store;

pub use adapter::{ /* unchanged */ };
pub use claude::ClaudeAdapter;
pub use codex::CodexAdapter;
pub use error::AiError;
#[cfg(any(test, feature = "test-util"))]
pub use fixture::FixtureAdapter;
pub use model::{ /* unchanged */ };
#[cfg(feature = "ollama")]
pub use ollama::OllamaAdapter;
pub use ops::{ /* unchanged */ };
pub use pi::PiAdapter;
pub use profile::{PermissionMode, Profile};
pub use session_id::new_native_session_id;
pub use store::{AiStore, Approval, Event, Run, Session};
```

Rules:

- F1. Neither `claude` nor `pi` has a Cargo feature (D31 C1): the two `pub use` lines are
  unconditional.
- F2. Export only the adapter structs. `ClaudeHandle`, `PiHandle`, the `MIN_*_VERSION` constants and
  every `argv`/`map`/`auth` item stay unexported, as `CodexHandle` is today. The guide quotes minimum
  versions as text (3.4) and reads them from the constants at the integrate head.
- F3. Wave 1 may already have added `PermissionMode` and `new_native_session_id` to lib.rs and to the
  manifest (the wave-1 prototype did). Wave 3 acceptance is the final file state above, so the dev
  keeps them and adds only what is missing. No duplicate `pub use`, no duplicate facade token.
- F4. `ProfileView` (`model.rs`) gains no field. Exposing `permission` to the panel is outside phase
  o (open choice O3).
- F5. Doc comments: `ClaudeAdapter` and `PiAdapter` already carry them from wave 2. `PermissionMode`
  and `new_native_session_id` carry them from wave 1. Wave 3 adds none.

### 1.2 `docs/api/sc-ai.txt`

Regenerate, do not hand-edit: `cargo +nightly-2026-10-02 public-api -p sc-ai --all-features -sss
--color never > docs/api/sc-ai.txt` (the command public-api.yml uses for other crates). Note: sc-ai is
not in that workflow's crate loop, so CI does not compare this file. Wave 3 regenerates it anyway;
adding sc-ai to the loop is outside the track (open choice O5).

Required differences against the wave-2 head, checked by the acceptance greps in 1.5:

```
pub struct sc_ai::ClaudeAdapter
impl sc_ai::AiAdapter for sc_ai::ClaudeAdapter
pub struct sc_ai::PiAdapter
impl sc_ai::AiAdapter for sc_ai::PiAdapter
pub enum sc_ai::PermissionMode          (present after wave 1)
pub fn sc_ai::new_native_session_id(u64) -> alloc::string::String   (present after wave 1)
```

plus the four `ClaudeAdapter::{capabilities,check,open,validate_profile}` lines and the same four for
`PiAdapter`, in the shape of the `CodexAdapter` lines (snapshot lines 279-284).

### 1.3 `boundaries/sc-ai/sc-ai.toml`

Only `[public] facade` changes in wave 3 (D19: `allowed_dependencies` is wave 1's). The final string
is the current one with these tokens added. Order is the file's own (adapters first):

```
facade = "PermissionMode, new_native_session_id, ClaudeAdapter, PiAdapter, CodexAdapter, error, OllamaAdapter, Ai, AiHost, AdapterRegistry, AiStore, AiError, AiAdapter, AiSessionHandle, ApprovalResolution, BackendEvent, EventSink, EventStream, Opened, RunOutcome, RunStart, SessionBinding, event_channel, MAX_TEXT_BYTES, EVENT_CAPACITY, FixtureAdapter, Profile, Session, Run, Event, Approval, SessionId, RunId, ApprovalId, RequestId, DecisionToken, BackendName, Capabilities, RunState, ApprovalKind, ApprovalState, Decision, EVENT_VERSION, Role, Message, CreateRequest, ApprovalView, RunView, SessionSnapshot, SendRequest, SendResponse, StopRequest, StopResponse, DecideRequest, DecideResponse, EventsAfterRequest, EventPayload, ProfileView, EventsPage, describe, register, AI_CREATE, AI_SEND, AI_STOP, AI_DECIDE, AI_EVENTS_AFTER, AI_PROFILES, AI_JOB_KIND, DEFAULT_PAGE, MAX_PAGE, SQLITE_SCHEMA, POSTGRES_SCHEMA, MYSQL_SCHEMA"
notes = "OllamaAdapter requires ollama. ClaudeAdapter drives the claude CLI and PiAdapter drives pi --mode rpc, both as child processes with no Cargo feature. FixtureAdapter is available in tests or with test-util. All production AI code is in this optional crate; no server feature."
```

`allowed_test_double_paths` is unchanged (W9, wave-2.md). No other table changes.

### 1.4 `crates/sc-ai/README.md`

Insert after the Ollama paragraph and before the `no_run` example (so the example stays the last
code block). Two paragraphs, exactly this content:

```markdown
Claude Code profiles use `backend = "claude"`. `ClaudeAdapter` runs `claude -p` with stream-json
input and output through `sc-invoke` session mode. It needs an absolute existing `workspace` or
`launch.cwd`, and `launch.env_passthrough` must name `HOME` and `USER` (macOS sign-in lookup) and
`ANTHROPIC_API_KEY` when an API key is used. A run starts only after `claude auth status` reports a
signed-in user; otherwise the operation returns `AI.CLAUDE_UNAUTHENTICATED`. Either an API key or
a `claude` login works. `check` also enforces the minimum CLI version.

pi profiles use `backend = "pi"`. `PiAdapter` runs `pi --mode rpc` from pi_agent_rust as a child
process; sc-ai has no Cargo dependency on it. The session file lives at
`<workspace>/.sc/pi-sessions/<session ref>.jsonl`. Register `ClaudeAdapter`, `PiAdapter` and
`CodexAdapter` under the backend names `claude`, `pi` and `codex`. Every profile takes
`permission = "ask"` (default: each tool call waits for `decide`) or `"auto"` (no tool call waits);
`PermissionMode` is the type.
```

`cargo test -p sc-ai --doc` must stay green; the README is the crate doc (`#![doc =
include_str!("../README.md")]`), and these paragraphs add no code block.

### 1.5 Acceptance (deterministic, no network)

```sh
grep -c '^pub use claude::ClaudeAdapter;$' crates/sc-ai/src/lib.rs      # 1
grep -c '^pub use pi::PiAdapter;$' crates/sc-ai/src/lib.rs              # 1
grep -c 'expect(dead_code' crates/sc-ai/src/lib.rs                       # 0
grep -c '^pub struct sc_ai::ClaudeAdapter$' docs/api/sc-ai.txt           # 1
grep -c '^pub struct sc_ai::PiAdapter$' docs/api/sc-ai.txt               # 1
cargo tree -p sc-ai | grep -c pi_agent_rust                              # 0 (ANC-007)
cargo clippy -p sc-ai --all-targets -- -D warnings
cargo test -p sc-ai
just lint                                                                # boundary tool reads the facade
```

The track adds no test file (its paths list has none). The facade is checked by the greps and by
template-ai-backends, which names both adapters from outside the crate. That the manifest and
lib.rs agree is checked by `just lint` (sc-lint-boundary, REQ-RUN-0381).

## 2. Track template-ai-backends

### 2.1 `template/crates/daemon/src/ai.rs`: registration

Import line (currently line 12):

```rust
use sc_ai::{AdapterRegistry, Ai, AiHost, BackendName, ClaudeAdapter, CodexAdapter, DecisionToken, OllamaAdapter, PermissionMode, PiAdapter, Profile};
```

New function, placed directly above `compose`. It is `pub` so the sqlite test in 2.6 can reuse it:

```rust
/// The backends a profile's `backend` may name. Add consumer-owned adapters here.
pub fn adapters() -> Result<AdapterRegistry, sc_error::Error> {
    Ok(AdapterRegistry::new()
        .with(BackendName::new("codex"), std::sync::Arc::new(CodexAdapter))
        .with(BackendName::new("claude"), std::sync::Arc::new(ClaudeAdapter))
        .with(BackendName::new("pi"), std::sync::Arc::new(PiAdapter))
        .with(BackendName::new("ollama"), std::sync::Arc::new(OllamaAdapter::new(None)?)))
}
```

`compose` splits in two so a test can supply its own registry. The body of the old `compose` moves
unchanged into `compose_with`:

```rust
pub async fn compose(stores: &service::Stores, config: &serde_json::Value, overrides: ProfileOverrides)
    -> Result<(Service, usize), sc_error::Error> {
    compose_with(stores, config, overrides, adapters()?).await
}

pub async fn compose_with(stores: &service::Stores, config: &serde_json::Value, overrides: ProfileOverrides,
    adapters: AdapterRegistry) -> Result<(Service, usize), sc_error::Error> {
    let mut profiles = profiles(config)?;
    let profile_count = profiles.len();
    apply_profile_overrides(&mut profiles, overrides)?;
    let sources = env_sources()?;
    let ai = Ai::new(ai_store(stores), profiles, adapters, sources, std::sync::Arc::new(Host)).await?;
    Ok((ai, profile_count))
}
```

Rules:

- T1. Backend names are exactly `codex`, `claude`, `pi`, `ollama`, lower case. They are the values
  of `profile.backend` and are documented in the README (2.3).
- T2. Everything stays inside `ai.rs`, which the `ai == false` ignore list already removes, so no
  `{% if ai %}` is added and ai=false renders no mention (REQ-RUN-0716/0717).
- T3. No Cargo or `workspace.template.toml` edit (D31 C1). `features = ["ollama"]` stays as is.
- T4. The "Add consumer-owned backend adapters here" comment moves into `adapters()`.
- T5. `daemon::ai` must be `pub mod` for the tests in 2.6. It already is (tests call
  `daemon::ai::ai_store`); the dev confirms and changes nothing else.

### 2.2 Config schema for the permission entry

One optional key per profile, under the existing ai-gated section:

```
ai.profiles.<profile id>.permission : "ask" | "auto"     (absent = "ask")
```

- Type is `sc_ai::PermissionMode`, serde `rename_all = "snake_case"`, so the only two accepted
  strings are `"ask"` and `"auto"`. Anything else (`"yolo"`, `"Ask"`, `""`, `null`) fails
  `profiles()` with the `sc_config::codes::deserialize(...)` error the function already returns.
- Layering is the existing one: `config/default.json`, optional `config/local.json`, then the
  environment source. The permission value of a profile is whatever the layered value says; the daemon
  adds no second source (D18: one profile is one harness).
- The key applies to new and resumed sessions alike because `Ai::open_handle` clones the profile at
  every open (`ops.rs:407-431`), so a changed mode takes effect at the next daemon start for every
  session, including ones created earlier. The guide says so (3.3).
- **Default profiles: none.** `template/config/default.json` keeps `"profiles": {}` byte for byte.
  Reasons: (a) a claude or pi profile needs an absolute, existing workspace that no generator answer
  supplies, and `{{project-name}}` is not a workspace; (b) sc-ai's own doctor check runs
  `claude auth status` (D34; or `pi --version` and an RPC handshake) for every
  configured profile, so shipping profiles would make a fresh project's `doctor` spawn CLIs that may
  be absent; (c) REQ-RUN-0720 and the phase-n guide say the list starts empty and warns. This
  replaces the plan's "profile examples in template/config/default.json" (open choice O1); JSON has
  no comments, and a profile entry that does not validate cannot sit in the map.
- **Examples** live in `template/README.md` under `{% if ai %}` (2.3) and are parsed by a test (2.6,
  `readme_profile_examples_deserialize`), so they cannot drift from the real schema.

### 2.3 `template/README.md`: new section

Insert a new `## AI profiles` section directly before `## Job environment sources`, wrapped in
`{% if ai %}` / `{% endif %}`. Verbatim:

````markdown
{% if ai %}
## AI profiles

`config/default.json` starts with `"ai": {"profiles": {}}`. Add profiles under `ai.profiles`, in
`config/default.json` or `config/local.json`. The profile id is the key. Supported `backend` values
are `codex`, `claude`, `pi` and `ollama`. Every profile except `ollama` needs an absolute, existing
`workspace` (or `launch.cwd`, which takes precedence) when a session is created.

`permission` is `"ask"` or `"auto"` and applies to new and resumed sessions. Unset means `"ask"`:
each tool call waits for an `ai decide`. `"auto"` approves every tool call without a human
decision, so use it only in a workspace you trust. Restart the daemon after changing it.

Claude Code and pi profiles, for example:

```json
{
  "ai": {
    "profiles": {
      "claude": {
        "backend": "claude",
        "model": "sonnet",
        "workspace": "/absolute/path/to/project",
        "permission": "ask",
        "launch": { "env_passthrough": ["HOME", "USER", "ANTHROPIC_API_KEY"] }
      },
      "pi": {
        "backend": "pi",
        "workspace": "/absolute/path/to/project",
        "permission": "auto",
        "launch": { "env_passthrough": ["HOME", "USER"] }
      }
    }
  }
}
```

Claude Code uses either a `claude` login or `ANTHROPIC_API_KEY`; a run fails with
`AI.CLAUDE_UNAUTHENTICATED` before it starts when neither is available. Name the provider key
variables your pi setup needs in `env_passthrough`. The daemon flag
`--ai-profile-permission PROFILE=ask|auto` replaces a profile's configured `permission` for this
run of the daemon. Minimum CLI versions are in the upgrade guide.
{% endif %}
````

Rules:

- R5. The JSON block must contain no `{{` and no `{%` (Liquid would consume them). The example above
  is pretty-printed so no two braces touch; `"launch": { "env_passthrough": [...] }` has a space
  after the brace. The render test (2.6) covers this.
- R6. The block is the only `json` fence in the section; the parse test reads exactly that block.
- R7. The section names no version number (versions live in the guide, 3.4).
- R8. The example profile for pi deliberately omits `model` (pi takes its model from its own
  configuration; `--model` is passed only when `model` is set) and uses `auto` while claude uses
  `ask`, so the example shows both values. Both are valid for either backend.

### 2.4 CLI override of permission (REQ-RUN-0724)

Flag: `--ai-profile-permission PROFILE=ask|auto`, repeatable, same shape as `--ai-profile-args`.

`ProfileOverrides` gains one field (the struct stays `Debug, Default`):

```rust
pub struct ProfileOverrides {
    pub args: Vec<String>,
    pub env: Vec<String>,
    pub permission: Vec<String>,
}
```

`args()` adds the third arg:

```rust
.arg(Arg::new("ai-profile-permission").long("ai-profile-permission").value_name("PROFILE=ask|auto")
    .action(ArgAction::Append).help("Replace the permission mode of a named AI profile"))
```

`apply_profile_overrides` gets a third loop after the env loop. Semantics are fixed: an assignment
**replaces** the profile's configured mode (it does not merge, and it is applied after config
loading); repeated assignments for one profile apply in command-line order, last wins; an unknown
profile id and a malformed or unknown mode are errors, not ignored.

```rust
for assignment in overrides.permission {
    const USAGE: &str = "--ai-profile-permission expects PROFILE=ask|auto";
    let (name, text) = assignment.split_once('=')
        .ok_or_else(|| sc_config::codes::deserialize(USAGE))?;
    let mode: PermissionMode = serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|_| sc_config::codes::deserialize(USAGE))?;
    let profile = profiles.get_mut(name)
        .ok_or_else(|| sc_config::codes::deserialize(format!("unknown AI profile `{name}`")))?;
    profile.permission = mode;
}
```

The closure in `compose_extension` that reads clap matches moves to a function so a test can call it
without a daemon, and the layered config load moves with it so a test can pass an empty environment
(without that the test would read the host process environment and be nondeterministic):

```rust
fn collect_overrides(matches: &clap::ArgMatches) -> ProfileOverrides {
    let collect = |name| matches.try_get_many::<String>(name).ok().flatten()
        .map(|items| items.cloned().collect()).unwrap_or_default();
    ProfileOverrides { args: collect("ai-profile-args"), env: collect("ai-profile-env"),
        permission: collect("ai-profile-permission") }
}

/// The `ai` section of the layered configuration. `env` is passed in so tests can use none.
pub fn load_ai_config(config_dir: &Path, env: Vec<(std::ffi::OsString, std::ffi::OsString)>)
    -> Result<serde_json::Value, sc_error::Error> {
    let app = sc_config::AppName::new(crate::APP_NAME)?;
    let values: serde_json::Value = sc_config::Layers::new()
        .push(sc_config::FileSource::new(config_dir.join("default.json")))
        .push(sc_config::FileSource::new(config_dir.join("local.json")).optional())
        .push(sc_config::EnvSource::new(app.env_prefix(), env))
        .load()?;
    Ok(values.get("ai").cloned().unwrap_or_default())
}
```

`compose_extension` calls `load_ai_config(config_dir, std::env::vars_os().collect())` and
`collect_overrides(matches)`. Behaviour is otherwise unchanged.

### 2.5 `ai=false` (REQ-RUN-0716, REQ-RUN-0717)

No template change is needed for these: all new code is in `ai.rs` (ignored when ai is false), the
README section is inside `{% if ai %}`, and `default.json` gets no edit. The checks are tests (2.6).

### 2.6 Tests (all deterministic: no sleeps, no network, no CLI spawned, no host environment)

Paths outside the plan's track list are needed and are open choice O2: `tests/unit/generation/
test_template_ai.py` and `template/crates/daemon/tests/ai_sqlite.rs`. `ai.rs` itself is in the track.

In `template/crates/daemon/src/ai.rs` `mod tests` (render for every ai=true db; pure, no store):

| Test | Asserts |
|---|---|
| `adapters_register_all_four_backends` | for `codex`, `claude`, `pi`, `ollama`, `adapters().unwrap().get(&BackendName::new(name))` is `Some`; an unregistered name (`"nope"`) is `None` |
| `claude_and_pi_capabilities_support_approvals_and_interrupt` | `capabilities()` of `claude` and `pi` report `approvals`, `interrupt` and `resume` true (no process) |
| `permission_defaults_to_ask_and_reads_both_modes` | `profiles()` on `{"profiles":{"a":{"backend":"claude"},"b":{"backend":"pi","permission":"auto"},"c":{"backend":"codex","permission":"ask"}}}`: a = Ask, b = Auto, c = Ask |
| `invalid_permission_is_a_typed_config_error` | for each of `"yolo"`, `"Auto"`, `""`, `null`: `profiles()` is `Err`, and `err.code()` equals `sc_config::codes::deserialize("x").code()` |
| `permission_reads_through_layered_config` | temp dir with `default.json` (`"permission":"ask"` for profile `claude`) and `local.json` (`"permission":"auto"`); `load_ai_config(dir, vec![])` then `profiles()` gives Auto; with no `local.json` gives Ask |
| `permission_override_replaces_configured_mode` | config profile `local` is `auto`; `apply_profile_overrides` with `permission: ["local=ask"]` gives Ask; the reverse gives Auto; other fields (`launch.args`, `launch.env`, `model`) are unchanged |
| `permission_override_last_assignment_wins` | `["local=ask", "local=auto"]` gives Auto |
| `permission_override_rejects_bad_input` | `"local"` (no `=`), `"local=yolo"`, `"local="`, `"missing=auto"` each `Err`; the first three code equals `deserialize`, and none changes any profile |
| `permission_flag_parses_through_clap` | `extension_args(clap::Command::new("t"))` with `--ai-profile-permission local=auto --ai-profile-permission other=ask`: `collect_overrides(&matches).permission == ["local=auto","other=ask"]`; no flag gives an empty vec |
| `readme_profile_examples_deserialize` | take `include_str!("../../../README.md")`, cut from the line `## AI profiles` to the next line starting `## `, extract the single fenced `json` block, parse it, run `profiles(&value["ai"])`; assert `claude.backend == "claude"`, `claude.permission == Ask`, `claude.model == Some("sonnet")`, `pi.backend == "pi"`, `pi.permission == Auto`, `pi.model == None`, each `launch.env_passthrough` is as in 2.3 |
| `readme_profiles_section_is_plain_markdown` | the extracted section contains neither `{{` nor `{%` (guards a future Liquid edit; the rendered file has no Liquid left, so this also fails if the render left a tag) |

Existing tests `host_cli_profile_overrides_replace_args_and_merge_env` and the others stay and are
updated only where `ProfileOverrides { .. }` literals need `permission: vec![]` (use
`..ProfileOverrides::default()`).

In `template/crates/daemon/tests/ai_sqlite.rs` (sqlite-only, ai-only; existing `#[cfg(feature =
"ai")]`), one new test for REQ-RUN-0724's "observes the override's value at child launch". The child
launch seam is `SessionBinding.profile`, recorded by `FixtureAdapter::bindings()`:

```rust
#[cfg(feature = "ai")]
#[tokio::test]
async fn permission_override_reaches_the_adapter_binding() {
    let _guard = hexide_testing::HangGuard::new();
    let root = tempfile::tempdir().expect("project directory");
    let stores = service::Stores::open(root.path().join("app.db")).await.expect("stores");
    let fixture = sc_ai::FixtureAdapter::new(vec![]);
    let adapters = sc_ai::AdapterRegistry::new()
        .with(sc_ai::BackendName::new("fixture"), std::sync::Arc::new(fixture.clone()));
    let config = serde_json::json!({"profiles": {
        "local": {"backend": "fixture", "permission": "auto"},
        "other": {"backend": "fixture"}}});
    let overrides = daemon::ai::ProfileOverrides { permission: vec!["local=ask".into()], ..Default::default() };
    let (ai, _) = daemon::ai::compose_with(&stores, &config, overrides, adapters).await.expect("AI composition");
    // create and send on "local" as ai_acceptance.rs does (fresh request ids), then on "other"
    let bindings = fixture.bindings();
    assert_eq!(bindings[0].profile.permission, sc_ai::PermissionMode::Ask);    // override replaced auto
    assert_eq!(bindings[1].profile.permission, sc_ai::PermissionMode::Ask);    // unset default
}
```

and a second binding pair with no override: `local` stays `Auto` (override absent leaves the
configured value). `send` awaits `open_handle` before returning (`ops.rs` dispatch), so the bindings
are present when `send` returns; if the dev finds otherwise, synchronize on the first committed
`RunStarted` event from `ai.event_stream`, never on time.

In `tests/unit/generation/test_template_ai.py`:

- `test_without_ai_has_no_phase_o_ai_surface` (new; render only, no build, like
  `test_without_ai_has_no_sc_ai_references_in_rust`: `self.render(...)` of `sqlite-ui-web.json`). Scan every text file under
  `crates/`, `config/`, `README.md`, `Cargo.toml` and `ui/src/` of the generated app (skip `target`,
  `node_modules`, `.git`). Assert none contains any of the exact, case-sensitive strings
  `ClaudeAdapter`, `PiAdapter`, `PermissionMode`, `ai-profile-permission`, `"backend": "claude"`,
  `"backend": "pi"`, `AI profiles`; and `json.dumps(config)` contains no `"permission"`. The existing
  `assertNotIn("ai", config)` and the no-`sc-ai`-in-Cargo.lock assertions stay (they are REQ-RUN-0716
  and 0717 as written).
- In `test_with_ai_includes_the_panel_store_and_operation_routes`: assert generated `ai.rs` contains
  `ClaudeAdapter`, `PiAdapter` and `ai-profile-permission`; the generated README contains
  `## AI profiles`; `config["ai"] == {"profiles": {}}` (default profiles stay empty, 2.2).

These tests ride the existing generation gate, so they need the generated-project build that test
already performs. Generated daemon `cargo test` for the unit tests runs through the existing sqlite-ai
generation layer; no new fixture file (the `sqlite-ai.json` fixture is the only ai=true one).

### 2.7 Line estimates (for the wave-cut budget)

| File | Production lines |
|---|---|
| `template/crates/daemon/src/ai.rs` | +45 (adapters 9, compose split 6, overrides 14, collect_overrides and load_ai_config 22, minus 6 moved) |
| `template/README.md` | +37 (inside `{% if ai %}`) |
| `crates/sc-ai/src/lib.rs` | +4 net |
| `boundaries/sc-ai/sc-ai.toml` | 2 lines changed |
| `crates/sc-ai/README.md` | +14 |
| tests | about +190 in ai.rs `mod tests`, +30 ai_sqlite.rs, +45 test_template_ai.py |

The daemon production budget in `tests/unit/generation/test_line_budgets.py` only warns; the largest
AI layout has headroom of about 15 lines at the recorded 2147 for sqlite, so expect an `OVER`
warning there and do not raise it in this wave (it is report-only).

## 3. Track docs-upgrade-o

### 3.1 Files

- `docs/upgrade/phase-o.md` (new). Title: `# Upgrading from phase N to phase O (unreleased)`.
  First paragraph links `phase-n.md` and says to apply it first.
- `docs/upgrade/phase-o-live-runs.md` (new): the evidence in section 4.

No edit to `phase-n.md` or `0.9.0.md`. `docs/upgrade/responses.rs` reads `0.9.0.md` only.

### 3.2 Section list of `phase-o.md` (headings are fixed; order is fixed)

1. `## Breaking: Envelope payload types derive JsonSchema` (run-40ra, pyr bound decision).
2. `## Breaking: OpenAPI component names for list responses`.
3. `## Breaking: Rust types that gained a field or variant`.
4. `## Choose a permission mode`.
5. `## Add the Claude Code and pi backends`.
6. `## Event timing and long lines`.
7. `## What changed in generated projects`.
8. `## Check the upgrade`.

### 3.3 Required content per section

**1. Envelope payload types derive JsonSchema.** Every type `T` used as `Envelope<T>`, and every item
type of a `Vec<T>` payload, must derive `schemars::JsonSchema` as well as `utoipa::ToSchema`. The
`ToSchema` implementation of `Envelope<T>` now requires `T: utoipa::ToSchema + schemars::JsonSchema`
(run-40ra). Who: any application that returns its own types from operations registered through
`sc-command`. Symptom: a compile error naming `JsonSchema` as an unsatisfied bound on your payload
type. Fix, exact code:

```rust
#[derive(serde::Serialize, utoipa::ToSchema, schemars::JsonSchema)]
pub struct WidgetView { pub id: i64 }
```

with `schemars = "1"` (the version in `workspace.template.toml`) added to the crate's dependencies.
State that template payloads already derive both, so generated projects need nothing, and that the
phase-n workarounds that existed only because of the old name clash (a named `AiProfiles` wrapper in
sc-ai, a transparent wrapper for the cron list in the template) are gone: return `Vec<Item>` directly.

**2. OpenAPI component names.** Responses that return `Vec<Item>` now use the component names
`Envelope_Vec_<Item>` and `EnvelopeSuccess_Vec_<Item>` (for example
`EnvelopeSuccess_Vec_ProfileView`); before, every such response shared `EnvelopeSuccess_Vec`, so the
document was wrong whenever two operations returned different lists. The runtime JSON is unchanged.
Who: clients generated from `api/openapi.json`. Fix: regenerate the client and the snapshot
(`api_bless`). A non-list payload keeps its name. Say that a same-name clash between two non-list
payload types is still not detected (run-40ra residual).

**3. Rust types that gained a field or variant.** A table; one row each, with the old and new code:

| Item | Change | Fix |
|---|---|---|
| `sc_ai::Profile` | new public field `permission: PermissionMode` (serde default `ask`) | struct literals add `permission: Default::default()`; JSON and config need no edit |
| `sc_ai::ApprovalKind` | new variant `Tool`, wire value `tool` (any tool that is neither a command nor a file change; the prompt names the tool) | exhaustive `match` arms add `Tool`; clients that switch on `kind` treat `tool` like an approval with the summary text as its label |
| `sc_ai::AiError` | new variant `ClaudeUnauthenticated`, code `AI.CLAUDE_UNAUTHENTICATED` | exhaustive matches add the arm; error handlers map the code like `AI.CODEX_UNAUTHENTICATED` |
| generated `ProfileOverrides` (`crates/daemon/src/ai.rs`) | new field `permission: Vec<String>` | consumer-edited copies add the field or `..Default::default()`; see section 7 |

Also state: the generated panel's approval type is `"command" | "file_change"` and draws any other
kind as a command. A `tool` approval therefore shows with the label "Command" followed by the text
`<tool>: <detail>`; approve and decline work unchanged (open choice O3, UI label outside phase o).

**4. Choose a permission mode.** Explain `permission: "ask" | "auto"` per profile and its default,
`ask`. Table (must match the adapters, wave-2.md, D35 and D36):

| Backend | `ask` | `auto` |
|---|---|---|
| claude | starts with `--permission-mode default --permission-prompt-tool stdio`; every tool call is an approval in the panel | starts with `--permission-mode bypassPermissions` (D35); no approval reaches the panel |
| pi | `--approval-mode always-ask`; pi's approval prompt is an approval in the panel | `--approval-mode yolo` |
| codex | sends approval policy `on-request` on `thread/start` and `thread/resume` | sends `never` with sandbox `workspace-write` |
| ollama | no tools, no approvals; the field is accepted and has no effect | same |

Required warnings, each its own sentence: (a) **Behaviour change for Codex.** Before phase o sc-ai sent
no approval policy and Codex used the user's own Codex configuration; now `ask` sends `on-request`
explicitly, so a Codex setup whose own config disabled prompts will prompt. To keep unattended runs,
set `"permission": "auto"`; note that `auto` also selects the `workspace-write` sandbox, which may
differ from the user's own sandbox setting. (b) `auto` approves every tool call including shell
commands and file writes; use it in a workspace you trust. (c) The mode applies to new and resumed
sessions and is read at daemon start, so restart after editing. (d) The override
`--ai-profile-permission PROFILE=ask|auto` for one run of the daemon, with an example command, and the
error for a bad value. Include the same JSON example as `template/README.md` 2.3 (byte-identical
block; reviewers diff it).

**5. Add the Claude Code and pi backends.** For an existing generated app: re-generate the ai sibling
as phase-n.md does and port `crates/daemon/src/ai.rs` changes: the `adapters()` function and the
`compose`/`compose_with` split. List exactly what to copy. Then the operator requirements:

- Claude Code: install `claude`; minimum version is the `MIN_CLAUDE_VERSION` constant at the release
  (D31 C6 verified 2.1.358), no maximum; sign in with `claude` (login) or set `ANTHROPIC_API_KEY`
  and list `HOME`, `USER` and the key in the profile's `launch.env_passthrough` (macOS sign-in lookup
  needs `USER`); a signed-out state returns `AI.CLAUDE_UNAUTHENTICATED` and starts no run; `doctor`
  runs the version and sign-in checks for each configured claude profile.
- pi: pi_agent_rust (`pi --mode rpc`), minimum `MIN_PI_VERSION` (0.9.0), no maximum; no Cargo
  dependency; session files go to `<workspace>/.sc/pi-sessions/<ref>.jsonl`, so add `.sc/` to the
  workspace's ignore file if it is a repository; name provider key variables in `env_passthrough`.
- Codex minimum `MIN_CODEX_VERSION` (0.180.0) is now enforced by `check`; below it `doctor` reports
  `AI.BACKEND_UNAVAILABLE`.
- All three: session ids are a UUID made from a ULID (they carry their start time); a resumed
  session uses the stored id; existing Codex sessions keep their Codex thread ids.
- Versions are the constants at the integrate head; the docs dev reads them and pastes the numbers
  (acceptance in 3.5).

**6. Event timing and long lines.** (a) `EventSink` now flushes batched text no later than 100 ms
after the first unflushed text, besides the 4096-byte and before-non-text flushes; a short reply now
arrives as one or more `text_delta` events during the run instead of one event at run end. Clients
must treat `text_delta` events as a sequence and not rely on one event per reply or a 4 KB minimum.
Event sequence numbers and the `version` field are unchanged. (b) `sc_invoke::spawn_session` is
unchanged and keeps its 64 KiB line cap; the new `spawn_session_with(spec, env, cancel,
SessionOptions::new().with_line_limit(n))` raises it for a caller, and an oversized line still ends the
stream with `INVOKE.BAD_OUTPUT`. The Claude and pi adapters use 8 MiB. (c) `Session::terminate` sends
SIGTERM to the process group (CTRL_BREAK_EVENT on Windows) and is a session end path alongside
`kill`. Use the exact names from `docs/api/sc-invoke.txt` at the integrate head.

**7. What changed in generated projects.** Split: with `ai` true (the new `adapters()` registration,
the `--ai-profile-permission` flag, the README section, `ProfileOverrides.permission`,
`compose_with`, `load_ai_config`; the generated sqlite test and unit tests) and with `ai` false
(unchanged: no new file, key, type or dependency; REQ-RUN-0717). REQ-RUN-0727's `extend` step is
already described in phase-n.md and this section does not restate it.

**8. Check the upgrade.** Commands, run against a daemon with a claude profile and a pi profile:

```sh
widget-app --json doctor
widget-app --json ai profiles
widget-app --json ai create --request-id demo-create-1 --profile claude
```

and what to expect: `ai profiles` lists `claude` and `pi` with `approvals` capability true;
`doctor` shows each profile's check; with no sign-in `ai create` fails with `AI.CLAUDE_UNAUTHENTICATED`.
Link `phase-o-live-runs.md` for a recorded example.

### 3.4 Style rules for the guide

- W3-S1. Follow `phase-n.md`'s shape: second-person, imperative, one fenced fragment per decision,
  short tables. No release numbers (the release is not cut). Title says "(unreleased)".
- W3-S2. Every JSON fragment is valid JSON with no placeholders other than the documented
  `/absolute/path/to/project`. Every shell fragment is a command that exists at the integrate head.
- W3-S3. The guide is the only place minimum versions are written as numbers.

### 3.5 Acceptance (deterministic)

```sh
grep -n 'JsonSchema' docs/upgrade/phase-o.md           # section 1 present
grep -c '^## ' docs/upgrade/phase-o.md                 # 8
grep -n 'permission' docs/upgrade/phase-o.md | head    # default ask, flag, table
grep -rn 'MIN_CLAUDE_VERSION\|MIN_PI_VERSION\|MIN_CODEX_VERSION' crates/sc-ai/src   # numbers in the guide equal these
python3 - <<'PY'   # every ```json block parses
import json,re,sys
t=open("docs/upgrade/phase-o.md").read()
for b in re.findall(r"```json\n(.*?)```", t, re.S): json.loads(b)
PY
```

The README and guide profile blocks are byte-identical; the dev confirms with a one-line diff of the
two extracted blocks and pastes the result on the bead.

## 4. Live-run evidence (o-12, template-ai-backends)

File: `docs/upgrade/phase-o-live-runs.md`. Recorded by hand, outside CI (REQ-AI-0041 rationale, ANC-006).
It is a record, not a gate: no script reads it. Deletion condition: a CI-runnable live lane exists or
the backends are removed.

Setup the dev records at the top: date, integrate commit SHA, OS, `claude --version`, `pi --version`,
`codex --version`, the generated project's fixture (`wizard/fixtures/sqlite-ai.json`, rendered with
`just new`), and that the daemon ran from the generated project at that SHA. The pi install method
used (wave-2.md 1.2: pi is not installed on the design machine; the ai-pi bead installs 0.9.0).

Scenarios. Each is run for the backend named, through the generated CLI and the SSE stream, and
recorded as: the command lines, the committed event list from `ai events-after --cursor 0` (type and
seq, with text trimmed to 80 characters), and the outcome row in the table below. Redact account email,
organisation, API keys, absolute home paths and session ids' last 12 hex digits.

| # | Backend | Scenario | Pass condition |
|---|---|---|---|
| L1 | claude | short reply, `permission: auto`, prompt "Say hello in five words" | at least one `text_delta` committed before `run_finished`; `run_finished` outcome completed; no approval row |
| L2 | claude | `ask`, prompt that writes `note.txt` in the workspace; approve via `ai decide` | `approval_requested` with kind `file_change`, file exists after approve, run completes |
| L3 | claude | `ask`, same prompt, decline | `approval_requested`, file absent, run completes with the tool result marked failed |
| L4 | claude | stop mid-run (`ai stop` during a long reply) | run ends `interrupted`; next `ai send` in the same session succeeds and the session id is unchanged |
| L5 | claude | sign-in: `HOME` set to an empty directory, no API key | `ai create` returns `AI.CLAUDE_UNAUTHENTICATED`, no run row exists |
| L6 | claude | API key path: env var only, no login | run completes |
| L7 | claude | resume: stop the daemon, start it, `ai send` on the earlier session | reply continues; same native id in the session snapshot |
| L8 | pi | short reply, `auto` | as L1 |
| L9 | pi | `ask`, write a file, approve | approval row, file exists, completes |
| L10 | pi | `ask`, decline | approval row, file absent |
| L11 | pi | stop mid-run | run ends `interrupted` (RPC abort), session reusable |
| L12 | pi | resume after daemon restart | continues; `<workspace>/.sc/pi-sessions/<ref>.jsonl` exists |
| L13 | codex | `auto` after phase o, a command-running prompt | no approval row; then `ask`: approval row appears |
| L14 | claude | `auto` on a resumed session (after L7), prompt that writes a file | file written, no approval row, run completes |
| L15 | pi | `auto` on a resumed session (after L12), prompt that writes a file | file written, no approval row, run completes |

pi facts wave-2.md lists as source-derived and unverified (section 1.2). The dev marks each
confirmed or refuted in the file, with the frame excerpt: (a) `--session` with a missing file works
together with `--mode rpc`; (b) the `ask_request` frame shape and that Allow/Deny answers take effect;
(c) workspace-trust prompts do not appear in RPC mode; (d) the tool names in the approval text;
(e) source-derived frames match a real binary (the recorded fixture diff). Claude's docs-only
`api_retry authentication_failed` frame is marked observed or not observed (it may not be reproducible;
not observed is acceptable and is stated, not omitted).

Rules:

- E1. Every row is pass, fail, or not run with a reason. Nothing is summarised as "works".
- E2. A failing row is filed as a bead against the adapter and leaves the docs bead open; the
  architect is told. o-12 never edits adapter code or re-words a failure into a pass.
- E3. The transcripts are copied from terminal output, not reconstructed. Stderr is kept.
- E4. A recorded pi transcript that differs from `crates/sc-ai/tests/pi/fixtures/ask-allow.jsonl` is
  reported to the o-9 (ai-pi) owner (wave-2.md states that fixture is source-derived), not fixed here.
- E5. The file states which rows were run by someone other than the dev who owns the docs bead, or
  that none were (no self-certification).

## 5. Choices made so two developers write the same code

| Id | Choice |
|---|---|
| W3-C1 | Backend names `claude`, `pi` (lower case), registered in the order codex, claude, pi, ollama |
| W3-C2 | Only `ClaudeAdapter` and `PiAdapter` are exported, plus `PermissionMode` and `new_native_session_id`; no handles, no version constants |
| W3-C3 | Default profiles: none; `default.json` is unchanged; examples in the ai-gated README section, parsed by a test |
| W3-C4 | `permission` is a per-profile string, `ask` or `auto`, absent = `ask`; invalid value is a config deserialize error |
| W3-C5 | Override flag `--ai-profile-permission PROFILE=ask|auto`: replaces, last wins, errors on unknown profile or value |
| W3-C6 | `compose` splits into `compose` and `compose_with(adapters)`; `adapters()`, `load_ai_config` and `collect_overrides` are separate functions so tests need no process, network or environment |
| W3-C7 | The child-launch observation is `FixtureAdapter::bindings()` in the sqlite test, synchronized by `send` returning |
| W3-C8 | ai=false checks scan generated text files for an exact token list; existing lock-file and key checks stay |
| W3-C9 | Guide: 8 sections, fixed headings, breaking items first; minimum versions stated only there; profile JSON block byte-identical to the README's |
| W3-C10 | Live evidence is one markdown record with scenarios L1-L13, not a script or CI lane |
| W3-C11 | `ProfileView` gains no `permission` field; the panel is untouched |
| W3-C12 | No Cargo, workspace.template.toml, or CI matrix change in wave 3 |

## 6. Open choices for the architect

- O1. The plan says profile examples go in `template/config/default.json`. This design keeps
  `"profiles": {}` and puts tested examples in the README (2.2). Reason: no valid, comment-free,
  always-working claude or pi profile exists without a real workspace, and shipped profiles would make
  a fresh project's `doctor` spawn CLIs. If you want shipped defaults, say so and the choice is a
  profile with `permission: "ask"` and the workspace supplied by a generator answer (a wizard change,
  larger than wave 3).
- O2. Paths to add to `template-ai-backends`: `tests/unit/generation/test_template_ai.py` (the
  ai=false checks named in the track item need it) and
  `template/crates/daemon/tests/ai_sqlite.rs` (the only ai=true render that can open a store). plan.toml
  is yours to edit; I did not touch it.
- O3. The UI package (`packages/sc-runtime-ui/src/ai/types.ts:33`, `panel.ts:286`, `panel.ts:753`)
  types approval kind as `"command" | "file_change"` and labels everything else "Command". After
  D31 C4 adds `ApprovalKind::Tool`, a claude or pi tool approval shows as "Command: <tool>: ..." and
  works, but the label is wrong and the type is narrower than the wire. No track owns
  `packages/**`. Recommendation: file a bead outside phase o; the guide states the behaviour (3.3).
- O4. Min versions: wave-2.md's Claude body says 2.1.323 (changelog-derived) while D31 C6 says 2.1.358
  (verified). This design makes the guide read the constant at the integrate head. Confirm that
  D31 C6 is the ruling so the constant is 2.1.358.
- O5. `docs/api/sc-ai.txt` is not compared in `public-api.yml` (sc-ai is missing from its crate
  loop). Adding it is a workflow change outside every track; I did not include it.
- O6. The guide's profile JSON is checked by diff against the README block and by JSON parse, not by
  a Rust test (docs/ is not in a crate). The phase-n `docs/upgrade/responses.rs` pattern would need a
  crate to include it; not done.
- O7. The Codex behaviour change (3.3 section 4, warning a) is a release-visible change caused by
  `Ask` now sending `on-request`. It is a consequence of REQ-AI-0036 (default ask) as planned; no
  ruling is asked, but the release notes owner should see it.

## 7. Verification commands per track

```sh
# facade checks (run by o-4)
cargo fmt --all && cargo clippy -p sc-ai --all-targets -- -D warnings && cargo test -p sc-ai
just lint
# template-ai-backends (each layer below renders and builds a project; one validation per commit)
python3 -m unittest tests.unit.generation.test_template_ai
just test-generation
# docs-upgrade-o
# the greps and JSON parse in 3.5; live-run file complete per section 4
```
