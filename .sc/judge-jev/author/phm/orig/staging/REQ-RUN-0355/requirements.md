# Requirement: Dependency edges the rendered workspace forbids

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0355: Dependency edges the rendered workspace forbids

**Status:** Active  

### Requirement Statement

The forbidden-edge table:

| Crate | Forbidden dependency |
|---|---|
| `cli` | `service`, `store-sqlite`, `daemon`, `sc-runtime`, `sqlx`, `axum` or `rmcp` as a normal (non-dev) dependency, directly or transitively |
| `api-types` | any other crate of the rendered workspace |
| `schema` | any SQL crate |
| any crate other than a `store-*` crate | `sqlx` directly |
| any crate other than the adaptor, or `service` on a one-store layout | a `store-*` crate (amended 2026-10-25) |
| `store-sqlite` | `service`, `daemon` or `cli` |
| any crate other than `daemon` | `sc-runtime` as a normal (non-dev) dependency |
| `desktop` | `sc-config`, `sc-transport` or `sc-runtime`, as a normal or dev-dependency (ADR-RUN-0303 point 9, amended 2026-12-19) |
| any crate other than `desktop` | `sc-runtime-desktop` as a normal (non-dev) dependency |
| any crate other than the `daemon` and `desktop` binaries | the `daemon` library |

**MUST NOT statements:**

- A crate of the rendered workspace MUST NOT have a dependency that the forbidden-edge table forbids for it.
- The rendered `cli` crate MUST NOT enable the `server` cargo feature of `sc-transport`.
- The rendered `cli` crate MUST NOT enable the `server` cargo feature of `sc-command`.

### Rationale

The rule that a CLI links no daemon-side dependency, and the build it is defined for, are owned by NFR-RUN-0001; these edges keep the generated workspace within it. `daemon` and `cli` do not depend on a store crate, so only `service` and the adaptor reach SQL.

### Success Criteria

**Acceptance Criteria:**

- [ ] In each rendered project, `cargo tree -p <project>-cli -e normal --prefix none` prints no line beginning with `sqlx `, `axum `, `rmcp `, `sc-runtime `, `<project>-service `, a store package, or `<project>-daemon ` (the name followed by a space). Amended 2026-10-25.
- [ ] In each rendered project, `sqlx` appears under `[dependencies]` only in `store-*` `Cargo.toml` files. Amended 2026-10-25.
- [ ] In each rendered project, `cargo tree -p <project>-cli -e features` shows no `server` feature of `sc-transport` or `sc-command`.
- [ ] For every rendered fixture, `cargo metadata --format-version 1` shows no crate other than `desktop` with a normal dependency on `sc-runtime-desktop`.
- [ ] For every rendered fixture, `cargo metadata --format-version 1` shows no crate other than the `daemon` and `desktop` binaries with a dependency on the `daemon` library.
- [ ] For every rendered fixture, `cargo metadata --format-version 1` shows `desktop` with no dependency of any kind (normal, dev or build) on `sc-config`, `sc-transport` or `sc-runtime`.

### Dependencies

**Related:**

- NFR-RUN-0001
- REQ-RUN-0301
- REQ-RUN-0354
- REQ-RUN-0356

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19.
