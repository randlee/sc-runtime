# Extensibility guidelines

Authority: `docs/framework-charter.md` (Extensibility rules), ADRs in `docs/architecture.md` and `docs/<crate>/architecture.md`.

1. Framework instantiates, project wires. Crates own lifecycle, transport, envelopes and assembly; generated projects own operations, routes, MCP tools, CLI commands, stores and schemas.
2. Every extension point a consumer needs is present in the generated scaffold and documented: where to add an operation, a store, a migration, an MCP tool, a CLI command, a UI screen. A scaffold that compiles but leaves the consumer to discover the extension point is incomplete.
3. One registration, every surface: an operation added once appears on HTTP, MCP and (as an HTTP client) the CLI; documentation (OpenAPI, MCP tool list, schema snapshots) is generated from the same source, never hand-copied.
4. Fewer public types, standard crates used the documented way. No registries, macros or helper frameworks in reusable crates unless they remove code in many consumers.
5. Do not freeze application architecture: template layout is illustrative.
6. Errors are part of the API: stable codes, causes and remediation; no stringly-typed failures on public surfaces.
7. Never limit consumer choice (`.sc/plan-anchor/plan-anchor-repo-guidelines.md`): features and answers add options; they do not remove existing ones.

Review consequence: a simplification finding that removes an extension point, its documentation or its test is a regression of the product promise, not a simplification. Decline it unless a record retires the extension point.
