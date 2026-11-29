# Non-Functional Requirement: `sc-transport` links axum only behind `server`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## NFR-TRN-0001: `sc-transport` links axum only behind `server`

**Status:** Active  

### Requirement Statement

`tokio` and `reqwest` are stated by the sc-runtime design. `serde` follows from the crate's own API:
the client methods are bounded by `serde::Serialize` and
`serde::de::DeserializeOwned` ([REQ-TRN-0005](REQ-TRN-0005.md)) and the
configuration type implements `serde::Deserialize`
([REQ-TRN-0001](REQ-TRN-0001.md)). `serde_json` decodes a buffered body so
`ResponseDecode` can keep `body_preview`. The list of default-feature direct
non-dev dependencies does not name `sc-observability-types`.
`allowed_dependencies` does not include it. `server` still adds only `axum`.

This item is the owner of the list of third-party crates `sc-transport` may
depend on. [REQ-RUN-0005](../../requirements.md) owns the workspace-internal
and forbidden edges and refers here for the third-party list.

**MUST statements:**

- In `crates/sc-transport/Cargo.toml` there MUST be a cargo feature named
  `server`.
- In `crates/sc-transport/Cargo.toml`, `axum` MUST be declared
  `optional = true`.
- In `crates/sc-transport/Cargo.toml`, `axum` MUST be enabled only by the
  `server` feature.
- In `crates/sc-transport/Cargo.toml`, with default features the direct
  non-dev dependencies MUST be exactly `tokio`, `reqwest`, `serde`, and
  `serde_json`.
- In `crates/sc-transport/Cargo.toml`, with the `server` feature the direct
  non-dev dependencies MUST be exactly those four (`tokio`, `reqwest`,
  `serde`, and `serde_json`) plus `axum`.
- All listener-binding code MUST be compiled only under
  `#[cfg(feature = "server")]`.
- The crate MUST build without the `server` feature.
- The crate MUST build with the `server` feature.
- The crate MUST pass its tests without the `server` feature.
- The crate MUST pass its tests with the `server` feature.
- `just test` MUST run `cargo test -p sc-transport`
  ([REQ-RUN-0004](../../requirements.md)).
- `just test` MUST run `cargo test -p sc-transport --features server`
  ([REQ-RUN-0004](../../requirements.md)).

**MUST NOT statements:**

- In `crates/sc-transport/Cargo.toml`, `server` MUST NOT be in the `default`
  feature list.
- The default build MUST NOT have `axum` anywhere in its normal dependency
  tree.

### Rationale

The CLI of a generated project depends on this crate for its client, and a
CLI binary must link none of axum, rmcp or sqlx
([NFR-RUN-0001](../../requirements.md)): linking the daemon's stack would
multiply its build time and binary size. Listener binding needs axum, so it
is opt-in. Cargo unifies features across one build, so under
`cargo build --workspace` this crate is compiled with `server` for every
member; whether such builds are exempt or the crate must be split is an
OPEN owned by [NFR-RUN-0001](../../requirements.md). The criteria below are
therefore all run with `-p sc-transport`. `just test` runs both test
commands because `cargo test --workspace` alone builds this crate only with
`server` enabled.

### Success Criteria

1. `cargo tree -p sc-transport -e normal --prefix none` prints no line
   beginning with `axum ` (the name followed by a space).
2. `cargo tree -p sc-transport -e normal --prefix none --features server`
   prints a line beginning with `axum `.
3. `cargo test -p sc-transport` passes, run by `just test`.
4. `cargo test -p sc-transport --features server` passes, run by
   `just test`.
5. `Cargo.toml` inspection: `default` does not list `server`; `axum` has
   `optional = true`.
6. `cargo tree -p sc-transport -e normal --depth 1 --prefix none` prints,
   after the first line (the crate itself), exactly four lines, beginning
   with `reqwest `, `serde `, `serde_json `, and `tokio `.
7. The same command with `--features server` prints, after the first line,
   exactly five lines, beginning with `axum `, `reqwest `, `serde `,
   `serde_json `, and `tokio `.
