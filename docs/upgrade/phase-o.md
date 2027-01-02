# Upgrading from phase N to phase O (unreleased)

Apply the [phase N upgrade guide](phase-n.md) first. Then update your SDK
dependencies for phase O. Cargo leaves generated source untouched, so
merge template changes separately. Update your operation response types
and regenerate your API clients.
If you run AI sessions, review the Codex permission change before restarting
the daemon. The last two sections cover generated projects and smoke checks.

## Breaking: Envelope payload types derive JsonSchema

If you register operations through `sc-command`, the OpenAPI implementation
for `Envelope<T>` now requires `T: utoipa::ToSchema + schemars::JsonSchema`.
If the compiler reports an unsatisfied `JsonSchema` bound, add
`schemars = "1"` to the payload crate's dependencies. Derive both traits on
each payload type, including the item type in a `Vec<T>`.

```rust
#[derive(serde::Serialize, utoipa::ToSchema, schemars::JsonSchema)]
pub struct WidgetView { pub id: i64 }
```

Generated payloads already derive both traits. You can return `Vec<Item>`
directly. Phase O removes the `AiProfiles` wrapper in `sc-ai` and the
template's transparent cron list wrapper. Remove similar wrappers in your
app if their only purpose was to give each list a distinct schema name.

## Breaking: OpenAPI component names for list responses

In phase N, different list operations shared `EnvelopeSuccess_Vec`, so one
operation could describe another's items. A `Vec<Item>` response now uses
`Envelope_Vec_<Item>` and `EnvelopeSuccess_Vec_<Item>`. For example,
`Vec<ProfileView>` uses `Envelope_Vec_ProfileView` and
`EnvelopeSuccess_Vec_ProfileView`. The JSON on the wire is unchanged.

From your generated project root, run the `api_bless` example through Just.

```sh
just api-bless
just api-check
```

Review the diff in `api/openapi.json` and regenerate clients from that file.
Non-list payloads keep their names. Choose distinct names for non-list
types yourself because the generator still misses collisions between them.

## Breaking: Rust types that gained a field or variant

| Item | Phase N usage | Phase O edit |
| --- | --- | --- |
| `sc_ai::Profile` | A struct literal omitted permissions. | Add `permission: Default::default()` for `PermissionMode::Ask`. Existing JSON still works. |
| `sc_ai::ApprovalKind` | A match covered `Command` and `FileChange`. | Handle `Tool` and include a wildcard arm for this now non-exhaustive enum. |
| `sc_ai::AiError` | Authentication handling covered `CodexUnauthenticated`. | Handle `ClaudeUnauthenticated` (`AI.CLAUDE_UNAUTHENTICATED`) like `AI.CODEX_UNAUTHENTICATED`. Add `BackendVersionUnsupported` to version error handling. |
| Generated `ProfileOverrides` in `crates/daemon/src/ai.rs` | Literals supplied `args` and `env`. | Add `permission: Vec::new()` for the new `Vec<String>` field or use `..Default::default()`. |

In clients that switch on the wire field `kind`, treat `tool` as an approval.
Show the tool name and detail from the summary. Update the panel to display the Tool label
in place of the old Command fallback. Approve and decline work as before.
Claude's Bash and pi's bash are commands. Claude's Write, Edit, MultiEdit
and NotebookEdit and pi's write and edit are file changes. Other tools use
`tool`.

## Choose a permission mode

Set `permission` on each profile in `ai.profiles`. Omission means `"ask"`.
Use the **AI profiles** example in the generated project's `README.md`
([template source](../../template/README.md)). To keep approvals on for a
profile named `claude`, merge this override into `config/local.json` over an
existing profile.

```json
{
  "ai": {
    "profiles": {
      "claude": { "permission": "ask" }
    }
  }
}
```

| Backend | `ask` | `auto` |
| --- | --- | --- |
| Claude Code | `--permission-mode default --permission-prompt-tool stdio` sends approval requests to the panel. | `--permission-mode bypassPermissions` bypasses prompts only when you explicitly select `auto`. |
| pi | `--approval-mode always-ask` sends prompts to the panel. | `--approval-mode yolo` |
| Codex | `on-request` on both `thread/start` and `thread/resume` | `never` with the `workspace-write` sandbox |

Ollama accepts the field and has no tools, so either value has the same effect.

**Codex behaviour changes even if you leave the field out.** Phase N let
your Codex configuration choose the approval policy. The explicit
`on-request` policy can prompt where you previously disabled prompts.
For unattended runs, select `"auto"` after checking that `workspace-write`
suits your project. It can differ from your previous sandbox.

**Use auto only in a workspace you trust.** It approves every tool call,
including shell commands and file writes. If the backend still requests a
decision, the adapter approves it without creating a pending panel entry.

The daemon reads profiles at startup. Restart it after edits.
The mode applies to new and resumed sessions. To override one daemon invocation, repeat
`--ai-profile-permission PROFILE=ask|auto` as needed. The last assignment
for a profile wins.

```sh
widget-app-daemon --ai-profile-permission claude=ask
```

Use lowercase values. A malformed assignment or an invalid mode such as
`Auto` fails with `CFG.DESERIALIZE` and the usage message
`--ai-profile-permission expects PROFILE=ask|auto`. An unknown profile ID also fails startup.

## Add the Claude Code and pi backends

Generate a sibling project with your current wizard answers and `ai` enabled.
Follow the [phase N guide](phase-n.md) for the database migration and UI
wiring if you are enabling AI for the first time. For the SQLite web example,
run this from the SDK checkout with a fresh destination.

```sh
just new ../widget-ai --var-file wizard/fixtures/sqlite-ai.json
```

Compare `crates/daemon/src/ai.rs` with the sibling. Copy `adapters()` and
the `compose` and `compose_with` functions together. Preserve your custom
registrations in `adapters()` alongside Codex, Ollama, Claude and pi.
The default path calls `compose_with` with that registry. Use `compose_with`
directly when you supply your own registry.

Install the CLI programs on the daemon host. These are minimum versions,
with no upper limit. Claude and pi need no extra Cargo feature. Set each
CLI profile's `workspace` to an existing absolute directory. An explicit
`launch.cwd` takes precedence.

| Program | Minimum | What to configure and check |
| --- | --- | --- |
| `claude` | 2.1.358 | Run `claude auth login` as the daemon user or supply `ANTHROPIC_API_KEY`. Include `HOME` and `USER` in `launch.env_passthrough` and include the key variable if used. macOS sign-in lookup needs `USER`. |
| `pi` | 0.9.0 | Install `pi_agent_rust` with `pi --mode rpc` support. Pass your provider key variables through `launch.env_passthrough`. Doctor checks `pi --version` and the RPC handshake. |
| `codex` | 0.180.0 | Doctor checks the version from the initialization response's `userAgent`. |

Claude's doctor check runs `claude auth status` and cannot detect an old
version. The first run checks `claude_code_version` in the initialization
message. A missing or old version fails that run. For
`AI.BACKEND_VERSION_UNSUPPORTED`, check `backend`, `minimum` and `found`
and install at least the indicated version. An unreadable version appears
as `unknown`.

Claude and pi use the 16 bytes of a ULID as a hyphenated UUID. Its first
48 bits encode the start time in milliseconds. Resume reuses the stored ID.
Codex keeps its server-assigned thread IDs. pi writes
`<workspace>/.sc/pi-sessions/<native_ref>.jsonl`. Add `.sc/` to your
workspace's ignore file to keep session history out of version control.

## Event timing and long lines

Append each `text_delta` in sequence. A short reply can arrive in several
events during a run. The event stream flushes buffered text within 100 ms
of the first unflushed text, at 4096 bytes, or before a non-text event,
whichever comes first. Event sequence numbers and `version` are unchanged.

`sc_invoke::spawn_session` keeps its 64 KiB line limit. To accept larger
tool results, use `spawn_session_with` and set the byte limit for that
session. Claude and pi use 8 MiB.

```rust
let options = sc_invoke::SessionOptions::new().with_line_limit(8 * 1024 * 1024);
let session = sc_invoke::spawn_session_with(&spec, env, cancel, options).await?;
```

An oversized line ends the stream with `INVOKE.BAD_OUTPUT`.
Use `Session::terminate` to request shutdown of the process group via
SIGTERM on Unix or CTRL_BREAK_EVENT on Windows. A Windows daemon without
a console cannot deliver CTRL_BREAK. A successful signal request leaves
the child free to finish. Drain output and wait for exit, or use
`Session::kill` when your own application requires a hard stop.

## What changed in generated projects

**With `ai=false`**, the generated daemon has a shared `extend` step even
when it has no AI extension. This change shipped in phase N and was missing
from its upgrade guide. If your copy predates it, port
`crates/daemon/src/extensions.rs` and the call in `ops.rs`. Register extra
operations and doctor checks there. The step receives the command registry,
the doctors registry, the drain token and `config_dir`, and returns the
extra routers to mount. Keep a single call. You need no AI configuration,
adapter module or AI dependency.

**With `ai=true`**, keep that same step and the AI registration. Alongside
the adapter changes, port `load_ai_config`, `ProfileOverrides.permission`,
the flag registration, `collect_overrides`, override validation and their
calls in `compose_extension`. Bring over the daemon unit tests, the
generated SQLite AI test for SQLite projects and the README's AI profiles
section. The default profile map remains empty.

## Check the upgrade

Start the daemon with profiles named `claude` and `pi`. Run the client
against that daemon, using a fresh request ID for each new session.

```sh
widget-app --json doctor
widget-app --json ai profiles
widget-app --json ai create --request-id demo-create-1 --profile claude
```

Check that doctor reports each profile and that both profiles advertise
`approvals: true`. If Claude is signed out, creation fails with
`AI.CLAUDE_UNAUTHENTICATED` before any run starts. Sign in and try again
with a fresh request ID. For recorded examples, see the release evidence
file `phase-o-live-runs.md`.
