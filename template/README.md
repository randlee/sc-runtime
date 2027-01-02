# Generated application

## Operations and API documentation

Register each shared operation in `crates/daemon/src/ops.rs` and declare its
dotted name and request type in `crates/api-types`. The HTTP path, MCP tool and
CLI command derive their names from that constant. Change the operation's
`Surfaces` to omit HTTP or MCP. Add HTTP-only or MCP-only extensions to the
native router for that presentation.

`just setup` generates the OpenAPI and enabled MCP tool snapshots.
After changing a route, tool or schema, run `just api-bless` and commit the
files in `api/`. Run `just api-check` to compare them with the current code.
Set `POSTGRES_DATABASE_URL` or `MYSQL_DATABASE_URL` to run live
response-schema tests for the corresponding layout.

## SQLite schema

SQLite opens and migrates the application file using the SQL in
`crates/store-sqlite/migrations/`. The migration connection closes before
the shared SQLite writer opens that file. Widget operations and cron keep
using the shared runtime database adapter.

Set `SC_TBLS` to the tbls executable when running the schema membership
tests. They compare the live migrated schema with `crates/schema/membership.toml`.

## Cargo package names

Cargo package names use `<project-name>-<crate-directory>`. For example,
`cargo test -p widget-app-api-types` selects the package in
`crates/api-types`. Use `api_types` in Rust imports.

{% if script_endpoints %}
## Script endpoints

`just setup` installs the pinned Pyright and pytest tools with plain pip.
`just lint` checks
`scripts/` in Pyright strict mode, and `just test` runs pytest and the Rust tests.
No uv, wheel, or maturin step is needed.

The Monty operation is enabled by default, without linking libpython. The Python
operation is opt-in: with CPython 3.14t available, build both the daemon and CLI
using `cargo build --workspace --features python`. That daemon requires the
matching libpython runtime when deployed. Pyright and pytest still check the
Python source in default builds.

If you enable Python after the initial setup, review and update the API
snapshots for that feature set with
`cargo run -p {{project-name}}-daemon --features python --example api_bless`.

The enabled typed operations are available through CLI, HTTP, and MCP:

```sh
{{project-name}} script monty_example --name Ada
{{project-name}} script python_example --name Ada
```

Both operations are read-only in CLI help, OpenAPI, and MCP annotations. The
examples read `scripts.greeting` and `scripts.cache` from the app configuration;
`count` is the live cache value. The greeting also reports the number of stored
widgets when a store connection is available. Each example logs through the
logger the app supplies. `service::scripts` owns the app objects and runners;
`daemon::scripts` composes the runners and registers the typed handlers. Edit
those app modules to add objects or Monty host functions.
`scripts.python_threads` configures the Python pool (two threads by default).

Monty runs `scripts/monty_example.mty` with JSON `input` and uses its last
expression as the response. The application registers `app_config`, `cache_get`,
`store_count` (when there is a store), and `log` on its invoker. The source is read
on every call from the runtime project's `scripts/` directory, beside `config/`.
Relative `scripts.directory` paths resolve once against the project root (the
parent of the loaded `config/` directory). An absolute path selects an external
script directory. A missing setting or directory fails startup with
`SCRIPT.CONFIG`; the daemon does not search ancestor or build-host directories.

`build-cli`, `build-daemon`, and `desktop-build` produce binaries. When deploying,
copy the generated `config/` **and** `scripts/` directories with the binaries:

```text
runtime/
  {{project-name}}-daemon
  config/default.json
  scripts/monty_example.mty
  scripts/python_example.py
```

Start the daemon with `runtime/` as its working directory. Copy `ui/dist/` too
when the application serves a UI. If configuration lives in a separate runtime
directory, either deploy `scripts/` beside its `config/` or set
`scripts.directory` to the absolute path of the installed scripts. Keep the
script sources available when distributing a binary; they are loaded on each
call.

Daemon cleanup awaits the service's Monty shutdown before returning.

Python calls `handle(input, conn, objects)` in `scripts/python_example.py`. On
SQLite layouts, the app opens a stdlib SQLite connection with `mode=ro`; the
same database file remains owned by the daemon's single writer. The runner
closes the connection after the call. On Postgres and MySQL layouts, the example
receives `None` and skips SQL; those examples build without a live database.

An application that needs writes can replace `connect(access, timeout)` with
its own connection factory, for example:

```python
import sqlite3


def connect(access: str, timeout: float) -> sqlite3.Connection:
    conn = sqlite3.connect("application.sqlite", timeout=timeout)
    conn.execute("PRAGMA journal_mode=WAL")
    return conn
```

This is an application choice: it adds a second writer beside the daemon's
writer lane. `timeout` is the connection's busy timeout in seconds; contention
can produce `sqlite3.OperationalError: database is locked`. Script code is never
retried. For Postgres, return a `psycopg.connect(read_only_role_url)` connection;
for MySQL, return a `pymysql.connect(...)` connection configured with a read-only
role. The database role enforces read-only access; sc-script adds no SQL parser
or connection wrapper.

Python scripts are trusted app code running inside the daemon. Timeout or
cancellation ends the caller's wait while its Python thread continues until the
script returns, so a custom read-write connection can still commit afterwards.
A full Python pool returns a typed busy error. Monty is the option for untrusted
scripts.
{% endif %}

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

## Job environment sources

Cron jobs{% if ai %} and AI profiles{% endif %} can select `env_source` with an absolute `cwd`.
For cron, use a directory inside a Git worktree. The default `map` reads
no files. Select `dotenv` to load `<cwd>/.env`. Select `config` to overlay
those values with the `env` string map from
`<cwd>/.{{project-name}}/{{project-name}}.json` and then
`<cwd>/.{{project-name}}/{{project-name}}.local.json`.
For example, put `{"env":{"LOG_LEVEL":"info"}}` in the project file.
Explicit job values override these files. Edit the cached sources in
`crates/daemon/src/env_sources.rs`.
