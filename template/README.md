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

{% if mcp_app %}
## MCP App View

The View reuses the widget form through `mcpClient` and calls existing tools;
it has no list operation. A list operation added to a View must accept `limit`
and `cursor` and return `next_cursor`. Run `just build-view` before compiling
the daemon after changing the embedded View.
{% endif %}
