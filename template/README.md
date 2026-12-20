# Generated application

## Operations and API documentation

The generated starter includes a widget example. Replacing it requires one
coordinated change across the operation, storage and presentation layers; do
not remove only its daemon registrations. Use this order:

1. Replace the widget request, response and operation-name types in
   `crates/api-types`. Keep the dotted operation names and schemas here as the
   shared contract.
2. Implement the replacement in `crates/service` and each enabled store
   layout. For SQLite, update `crates/store-sqlite/migrations/`, the schema
   types and the membership description together.
3. Register each enabled operation exactly once in
   `crates/daemon/src/ops.rs`. Set its `Surfaces` for the HTTP and MCP
   presentations you support.
4. Update CLI parsing and dispatch in `crates/cli/src/lib.rs`; operation names
   come from `api-types`, but the command variants and request conversion are
   explicit.
5. Replace the widget form and screens in `ui/src/`, and update
   `crates/daemon/src/view.rs` if the MCP App View resource URI changes.
6. Update operation checks in `crates/cli/tests/`, daemon parity tests,
   `ui/parity.json`, and the browser, desktop and View smoke tests. Remove old
   widget request and schema references from every test surface.
7. Regenerate the OpenAPI and enabled MCP tool snapshots in `api/` with
   `just api-bless`; `just api-check` verifies they match the registrations.

After the replacement, render a fresh combined fixture and run its template
checks. The combined fixture exercises the SQLite store, browser and desktop
UI, and MCP App View, so it catches stale widget types and operations that a
single-surface check misses.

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
