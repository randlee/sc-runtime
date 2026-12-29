# Phase-m intent

Make error passing between crates simple, in sc-runtime and in the apps it generates (ANC-001). Every published crate declares its error codes once with `sc_error::error_codes!`; that generated enum is its one error enum, and errors cross crates as `sc_error::Error` through `?` with no conversion code (ANC-002, ANC-006). Generated apps depend on sc-error directly and declare their own codes; sc-runtime neither wraps nor re-exports it (ANC-005). Script failures, Python and Monty, become sc-error codes (ANC-006).

The CLI, HTTP and MCP return the `sc-error/1` document in place of `OpError`; the npm UI package moves in the same phase, and the release carries upgrade notes (ANC-003). sc-runtime requires sc-error 0.2.0 or later with no upper bound (ANC-004); 0.2.0 is on crates.io.

Four extension modules are built here and later move to the sc-error repository (ANC-008..011): `sc-error-http` (error to HTTP status and body), `sc-error-cli` (error to exit code and stderr text or JSON), `sc-error-py` (Python error values) and `sc-error-ts` (TypeScript types from the sc-error schema). Each is a self-contained folder that depends on sc-error and nothing in sc-runtime, published at 0.2.0.

Three waves (ANC-007): wave 1 sc-command, sc-storage, sc-invoke and the four extension modules sc-error-http, sc-error-cli, sc-error-py and sc-error-ts, which depend on nothing (aggressive); wave 2 the remaining crates (normal); wave 3 the template, the npm UI package, error-code docs, upgrade notes and the release lineup (conservative). Architect decisions: decisions.md.

Not in this phase: sc-observability integration (owned by the sc-error/sc-observability teams).
