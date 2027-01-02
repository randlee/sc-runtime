# Requirement: Standard crates, used the documented way

**Status:** Active  
**Version:** 1.8.0
**Created:** 2026-09-19  
**Last Updated:** 2027-01-01
**Owner:** Rand Lee  

---

## NFR-RUN-0003: Standard crates, used the documented way

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (phase-m, ANC-002, ANC-008, architect decision D15): rows are added for errors (`sc-error`), Python bindings (`pyo3`) and the TypeScript error type (`json-schema-to-typescript`).

Amended 2026-12-27 (phase-m, architect decision D47): a row is added for JSON parsing in `sc-error-py` (`serde_json`), because `sc-error` has no JSON parser.

Amended 2026-12-27 (phase-m P6, architect decision D56): a row is added for JSON Schema validation in sc-error-ts tests (`ajv` 8, a development dependency only).

Amended 2026-12-31 (phase-n D14, D1, D3): rows are added for the AI panel (`@nuxt/ui` `>=4.7.0` with Tailwind and `vue-router`, loaded only by the `./ai` entry point of `@synaptic-canvas/runtime-ui`) and for `.env` parsing in `sc-config` (`dotenvy`, minimum version only).

Amended 2027-01-01 (phase-o architect decision D3 (pyr)): a row is added for ULID generation for sc-ai native session ids (REQ-AI-0037) (`ulid`, minimum version only).

Amended 2027-01-01 (phase-o sprint o-2, architect decision D39: Windows process group only for session spawns): a row is added for Windows process groups in `sc-invoke` (`windows` `>=0.62`, target `cfg(windows)` only, minimum version only).

The chosen crates are:

| Job | Crate |
|---|---|
| HTTP server and router | `axum` 0.8 |
| MCP server | `rmcp` 3.x (`StreamableHttpService`, `#[tool]`, `#[tool_router]`) |
| OpenAPI | `utoipa` and `utoipa-axum` (`OpenApiRouter`, `routes!`) |
| SQL | `sqlx` 0.9 |
| CLI parsing | `clap` derive |
| database schema documentation | `tbls` (pinned version, run on each migrated engine) |
| desktop shell | `tauri` 2 |
| UI build and types | `vite`, `vue`, `openapi-typescript` |
| HTTP client | `reqwest` 0.13 |
| template rendering | `cargo-generate` |
| errors | `sc-error` 0.2.0 or later (`error_codes!`, `sc_error::Error`) |
| Python bindings | `pyo3` |
| JSON parsing in `sc-error-py` | `serde_json` `>=1` |
| TypeScript error type | `json-schema-to-typescript`, run on sc-error's `schema/error-1.json` |
| JSON Schema validation in sc-error-ts tests (dev only) | `ajv` 8 |
| AI panel UI components | `@nuxt/ui` `>=4.7.0`, with Tailwind and `vue-router` |
| `.env` parsing in `sc-config` | `dotenvy` |
| ULID generation for sc-ai native session ids (REQ-AI-0037) | `ulid` |
| Windows process groups for session spawns in `sc-invoke` (target `cfg(windows)` only) | `windows` `>=0.62` (features `Win32_System_Console`, `Win32_System_Threading`) |

**MUST statements:**

- Every building block of the four library crates and of the template MUST be the chosen crate that the table names for its job.
- The four library crates and the template MUST use each chosen crate the way that crate's own documentation shows.

**MUST NOT statements:**

- A public API in `crates/` or in `template/` MUST NOT contain a wrapper type around an `axum`, `rmcp` or `sqlx` type, except `sc-command`'s `Ops::add`, `Built` and `Surfaces` ([ADR-RUN-0001](../../architecture.md) point 4; decision run-phase-j.178).

### Rationale

A wrapper or a hand-rolled substitute would be code this project has to maintain and every generated project has to learn, where a standard crate already does the job and is already documented. Standard designs are preferred over hand-rolled pieces throughout. For example, the project passes `sc_runtime::Daemon::builder()` an ordinary `utoipa_axum::OpenApiRouter` and an ordinary `rmcp` service. The decision that standard designs are preferred, and that this item, [NFR-RUN-0204](../NFR-RUN-0204/requirements.md), [NFR-RUN-0205](../NFR-RUN-0205/requirements.md) and NFR-RUN-0004 enforce it, is recorded in ADR-RUN-0008.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `arch-qa` architecture review checks the public API of each of the four crates against ADR-RUN-0001, which states that the framework builds the parts and the project wires them in ordinary Rust. It reports no public newtype or trait whose only purpose is to hide an `axum`, `rmcp` or `sqlx` type.
- [ ] Inspection of the template and `sc-command`: the template registers every operation through `ops.add` (phase-j intent A7, which amends this record), and `ops.add` builds the route on a `utoipa_axum::OpenApiRouter` and the MCP tool through each library's own builders.

### Dependencies

**Related:**

- NFR-RUN-0204
- NFR-RUN-0205

### Related Documents

NFR-RUN-0004 and ADR-RUN-0008, ADR-RUN-0001 in `docs/requirements.md` and `docs/architecture.md`. Split from the phase-j amendment of NFR-RUN-0003: the prohibited-machinery items moved to NFR-RUN-0204 and NFR-RUN-0205.
