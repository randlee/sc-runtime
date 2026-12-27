# Requirement: One operation, three surfaces, one service function

**Status:** Active  
**Version:** 1.4.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RUN-0201: One operation, three surfaces, one service function

**Status:** Active  

### Requirement Statement

This is a property of a project generated from `template/`, demonstrated by
the template's example operation `widget.create`. An operation definition is
a request struct and a response struct in the generated `api-types` crate plus
one async service function in the generated `service` crate. For the example,
the operation definition is:

```rust
// crates/api-types
#[derive(Serialize, Deserialize, JsonSchema, ToSchema)]
pub struct CreateWidget { pub name: String }

// crates/service
pub async fn create_widget(s: &Stores, input: CreateWidget)
    -> Result<Widget, sc_error::Error>;
```

Amended 2026-12-19 (phase-j, intent A7): an operation is registered once
through the typed `ops.add` function of `sc-command` and reaches each enabled
surface by default; it may opt out of a surface through its `Surfaces` value.
REQ-RUN-0346 states and owns these rules. Surface code is the REST handlers,
MCP tools and CLI commands of a generated project; it converts its input into
the `api-types` request struct, calls the service function and converts the
result. The three surfaces reach the service function as follows:

| Surface | Where | How it reaches the service function |
|---|---|---|
| REST | `POST /ops/widget.create`, built by the operation's `ops.add` call | the handler takes `Json<CreateWidget>`, calls `service::create_widget`, returns `Envelope<Widget>` through `.into()` |
| MCP | tool `widget_create`, built by the operation's `ops.add` call | the tool takes `Parameters<CreateWidget>`, calls `service::create_widget`, returns through `.into_mcp()` |
| CLI | `crates/cli` | `clap` command builds a `CreateWidget`, sends it with `sc_transport::Client::post("/ops/widget.create", &input)`; the daemon's REST handler then calls the service function |

The `sc_transport::Client` method names are illustrative until the
contract sprint pins them ([REQ-TRN-0005](../../sc-transport/requirements.md)).
Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-005): a service function
returns `sc_error::Error` in place of `OpError`, and the `service` crate
depends on `sc-error` directly; `Stores` is defined in the `service` crate
(amended 2026-12-27, phase-m decision D38: registration is in `daemon`,
REQ-RUN-0302). Both facts, and
the rest of the generated crate graph, are owned by REQ-RUN-0354,
REQ-RUN-0356 and ADR-RUN-0303 (amended 2026-12-27, phase-m pass 2; this
replaces the former owner reference REQ-RUN-0301).

Which derives the struct carries, and that the same struct is the rmcp
`Parameters<T>` input, is conditional on
[ADR-RUN-0203](../../architecture.md) (spike row V2 of
[REQ-RUN-0102](../../requirements.md)). Sprint a-1 made that ADR Active and
proved V2, so these clauses stand. The rule that every surface calls one service
function does not depend on it.

That a REST handler, MCP tool or CLI command does not call `sqlx`, and that
`sqlx` is a dependency of the generated `store-*` crates only, are stated and
owned by REQ-RUN-0355 (no crate other than a `store-*` crate depends on `sqlx`
directly). The `service` crate reaches SQL only by calling the typed query
functions that a store crate exports.

A project MAY give REST and MCP different JSON shapes at the edge, provided
both are converted to the same service-function input type before the
service function is called. The template example uses one struct for all
three surfaces. Nothing in the `sc-runtime` crate enforces either choice.

**MUST statements:**

- Each operation MUST have exactly one operation definition.
- Surface code MUST contain no logic other than the call of the operation's service function and the conversion of its input and result.

**MUST NOT statements:**

- Surface code MUST NOT contain SQL.
- Surface code MUST NOT call a store crate directly.

### Rationale

The failure this architecture exists to prevent is the three surfaces
drifting apart: a CLI command that behaves differently from the REST route of
the same name, or an MCP tool that grows its own query. With one service
function as the only path to SQL, a fix or a validation rule is written once
and every client gets it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A host-safe test in the generated project starts one daemon with `sc_runtime::testing::DaemonFixture` and creates three widgets with distinct names: one by `POST /ops/widget.create`, one by an MCP `tools/call` of `widget_create` sent to `/mcp`, and one through the CLI command path using the same parsed arguments, endpoint resolver, `sc_transport::Client`, and envelope renderer as production, but without spawning the CLI binary. The test does not prescribe a permanent helper function, trait, mock transport, or generated unit-test layout. It then reads all three back with `widget.get` and asserts each is returned with the name it was created with. One real CLI-binary smoke runs separately on an isolated runner under NFR-RUN-0010.
- [ ] `cargo metadata` in the generated project shows `sqlx` as a direct dependency of `store-*` packages only.
- [ ] `grep -rn 'sqlx' crates/api-types crates/service crates/daemon crates/cli` in the generated project prints nothing.
- [ ] Inspect each handler passed to `ops.add` in `crates/daemon`: its body is a call to a `service::` function plus a conversion, with no other logic. Amended 2026-12-19.
- [ ] Inspect `crates/daemon` and `crates/cli`: no handler, tool or command contains SQL or names a `store-*` crate.

### Dependencies

**Related:**

- REQ-RUN-0354
- REQ-RUN-0356
- ADR-RUN-0303
- REQ-RUN-0346
- REQ-RUN-0355

### Related Documents

REQ-TRN-0005, REQ-RUN-0102, ADR-RUN-0203 and NFR-RUN-0010 are in `docs/sc-transport/requirements.md`, `docs/requirements.md` and `docs/architecture.md`.
