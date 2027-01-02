# Upgrading from 0.9.0 to phase N (unreleased)

**AI is off by default. Setting a working directory alone never loads
`.env`.** Existing applications can adopt the invocation and scheduler
changes without adding a chat backend or a UI.

If you are coming from 0.8, apply the [0.9.0 migration](0.9.0.md) first.
It covers the `sc-error/1` document returned by CLI, HTTP and MCP operations
and the corresponding client changes.

Types used in `Envelope<T>` must derive `schemars::JsonSchema` as well as
`utoipa::ToSchema`.

## Choose what a job receives

Route one-shot jobs through `sc_invoke::Invokers::invoke`. Put these optional
fields in the job's `spec`, alongside its normal invoker settings.
This fragment passes one process variable and sets a job-specific value.

```json
{
  "env_source": "map",
  "env_passthrough": ["PATH"],
  "env": { "LOG_LEVEL": "info" }
}
```

| Selection | Effect |
| --- | --- |
| Omit `env_source` | Use the default for the job kind, if configured. Otherwise use no named source. |
| `"map"` | Bypass the kind default. Explicit values and requested process names still apply. |
| `"dotenv"` | The generated daemon reads `<cwd>/.env`. A missing file contributes nothing. Malformed or unreadable files fail resolution. |
| `"config"` | The daemon overlays dotenv values with the top-level `env` string map in `<cwd>/.<app>/<app>.json`, then `<cwd>/.<app>/<app>.local.json`. |

Use omission or `"map"` for no source. The string `"none"` is not the
built-in selector. A named source needs an absolute `cwd` and registration
in the registry used by that job. Register your `EnvSource` implementations
through `Invokers::env_sources_mut()` and use `EnvSources::set_default` for
a per-kind default. The generated daemon registers both sources for cron and
for AI when enabled. The adapters in `crates/daemon/src/env_sources.rs` use
`sc_config::DirectoryCache`. Replace `<app>` with the generated project name.
Move any source values from `config/default.json` to the project or local file.

Later values win in this order, with case-insensitive key matching.

1. Values returned by the selected source.
2. Names in `env_passthrough` that exist in the daemon process.
3. The job's `env` map.
4. The caller's `Env`.

For example, a caller passing `LOG_LEVEL=debug` overrides the fragment above.
Keep credentials out of saved jobs. `JobEnv` redacts debug output but
serialization retains the values.

### Interactive children

For a long-lived child, fill in `sc_invoke::LaunchSpec` with a program,
arguments and an absolute, existing directory. Resolve the environment once
with `EnvSources::resolve` and pass the resulting owned map to
`spawn_session(&spec, env, cancel)` on the Tokio runtime. The launcher uses
the supplied map directly. Take stdin once with `take_stdin()`, read bounded
stdout lines with `next_line().await`, then close stdin before `wait().await`
if the child needs EOF. Use `kill().await` to terminate and reap it.

## Migrate scheduled jobs

Remove `CronApp::env` from your implementation. Keep `on_result` for reporting
failures. Add these fields to Rust `NewSchedule` and `Schedule` literals to
retain the no-source behavior of older serialized rows.

```rust
env: sc_invoke::JobEnv::default(),
env_source: None,
env_passthrough: Vec::new(),
```

Move any saved values to those fields. A duplicate inside `job.spec` must
agree with the schedule. The generated cron add operation takes the fields
from `job.spec` and checks passthrough names against
`cron.environment.allow_process` in `config/default.json` (initially `PATH`
and `HOME`). That list grants permission. Each job still selects its names.

Cron uses `map` when the source is omitted. To use `dotenv` or `config`, supply
an absolute `job.spec.cwd` inside a Git worktree. Cron checks the canonical
directory when adding and running the job. There is no caller-supplied
`scope` field. Update list consumers to read `ScheduleView.env_names`,
`env_source` and `env_passthrough` instead of expecting saved values.

## Add AI to a generated application

Omit `ai` or set it to `false` for the same generated output. The resulting
app exposes no AI operations or routes and includes no AI migrations,
profile configuration, `sc-ai` or Nuxt UI dependency. You may still see
AI names in disabled Rust blocks and tests that check route absence.

For an existing app, generate a sibling project with the same answers and
change only `ai` to `true`. Review its diff before porting changes. Choose
SQLite, PostgreSQL, MySQL or a combined SQLite/remote layout. The generator
rejects `db: "none"` with AI enabled.

The [SQLite example](../../wizard/fixtures/sqlite-ai.json) selects a web UI.
Run this command from the repository root with a fresh destination.

```sh
just new ../widget-ai --var-file wizard/fixtures/sqlite-ai.json
```

1. Carry over the workspace dependencies, service store access, daemon and
   CLI features, API request types, operation bindings and event route.
   Apply the selected store's `0002_ai.sql` migration before opening AI.
   If your migration number is taken, give the new migration a free number.
2. For a web UI, merge the dependencies in `ui/package.json` and the
   `AiPanel` mount in `ui/src/App.vue`. Import the panel from
   `@synaptic-canvas/runtime-ui/ai`. Keep ordinary client imports on the
   package root.
3. Edit `ai.profiles` in `config/default.json`. It starts empty. For example,
   merge this fragment after replacing the model with one installed locally.

```json
{
  "ai": {
    "profiles": {
      "local": { "backend": "ollama", "model": "llama3.2" }
    }
  },
  "doctor": { "skip_checks": [] }
}
```

Move an existing `ai.skip_checks` list to `doctor.skip_checks`. The generated
daemon registers its optional argument, operation-description, and composition
hooks through the shared extension list. AI-specific hooks stay in the AI
module. Database-backed stores expose `selected_database()` for extensions
that need the existing selected store; it does not open a second connection.

The template enables the `ollama` feature of `sc-ai` and uses
`http://127.0.0.1:11434`. Direct SDK consumers must enable that feature for
`OllamaAdapter`. For Codex, use `"backend": "codex"` and an absolute existing
`workspace` or `launch.cwd` (which takes precedence). The default command is
`codex app-server`. Provide access to an authenticated installation using the
profile's `launch.env_passthrough` or a registered source. The daemon flags
`--ai-profile-args 'PROFILE=JSON_ARRAY'` and `--ai-profile-env PROFILE=KEY=VALUE`
replace the argument vector or one environment value for an existing profile.

## Check the running app

With the generated daemon running, use the generated CLI. The example binary
is `widget-app`. Use `--json` to print operation results.
Use a fresh create request ID for each new conversation and
reuse it only to retry that creation.

```sh
widget-app --json doctor
widget-app --json ai profiles
widget-app --json ai create --request-id demo-create-1 --profile local
```

Set `SESSION_ID` to the value of `data.session_id` in the successful create
envelope. Send IDs are unique within a session. With `--follow`, the CLI polls
`ai.events_after`, prints and flushes one JSON event per line, and uses each
page's `next_cursor` for the next request. It waits between empty pages and ends
on `run_finished` or `outcome_unknown`, including recovered Unknown runs.

The CLI registers optional commands through a shared extension list of clap
subcommands and output handlers. AI parsing and follow polling live in the optional
AI module; AI-disabled generation omits that module and its tests entirely.

```sh
widget-app --json ai send --request-id demo-send-1 --session-id "$SESSION_ID" --text "Hello"
widget-app --json ai events-after --session-id "$SESSION_ID" --cursor 0 --follow
```

Use `ai stop` to interrupt a run. For an approval, `ai decide` needs the
session ID, approval ID, decision token and an `approve` or `decline` decision.
The browser consumes server-sent events at `/ai/sessions/{session_id}/events`.
On generated HTTP daemons, AI operation and event-stream requests are accepted
only for a Host in `daemon.allowed_hosts`. A rejected Host receives HTTP 400
with `RUNTIME.HOST_REJECTED` (REQ-RT-0011, ADR-RT-0006); when a browser
sends `Origin`, it must match the allowed Host, and a rejected Origin receives
HTTP 400 with `INPUT.INVALID` (REQ-RT-0011, ADR-RT-0008).
Native CLI requests may omit `Origin`. For event-stream reconnects,
`Last-Event-ID` takes precedence over `?cursor`; without either, replay starts
after sequence 0.

The current generated UI pins Vue 3.5.48, Vite 6.4.6, Playwright 1.66.1 and
Nuxt UI 4.13.3. Keep these versions aligned when upgrading the generated AI
panel and its browser tests.

The generated CLI exposes `system.doctor` as `doctor`, including with AI
disabled. Inspect findings for profile and configuration problems. The CLI's
comma-separated `--skip` names combine with `doctor.skip_checks`. For a custom application, register checks
on `sc_command::Doctors` and call `add_to` on the operation registry. Share
the registry with the runtime via `.doctors(...)`. For verified MCP session
counts, pass the same session manager used by the MCP service to
`.mcp_sessions(...)`.

See the [release notes](../releases/phase-n.md) and the
[sc-ai composition example](../../crates/sc-ai/README.md).
