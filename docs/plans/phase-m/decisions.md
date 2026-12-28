# Phase m architect decisions

Decided by pyr (hexide-bd-architect, run) on 2026-12-27 under the locked anchors. Every decision here can be reversed. Each is listed in the phase-end report (Rand, 15 Dec: "Decisions are made during phase and reported to oversight, but not blocking the phase").

## Records step

- D1. `ErrorDocument` (sc-error-http, REQ-SEH-0005) is the serde form of the sc-error/1 document. `Envelope<T>.error` is an `ErrorDocument`, and handlers return `sc_error::Error`. ADR-CMD-0004 supersedes ADR-CMD-0001.
- D2. Variants of `error_codes!` hold plain values only. An underlying error is the `sc_error::Error` source, lists go into `details`, and the sc-error class replaces `kind()` accessors.
- D3. The sc-error-py attribute for the `class` key is named `class_`.
- D4. sc-error-py is published on crates.io and `@synaptic-canvas/sc-error` on npm.
- D5. ANC-005 covers every generated crate that declares an error type or has a fallible public function (REQ-RUN-0713, REQ-RUN-0354).
- D6. Deprecated and Deferred records bind nothing and get no new obligations; this covers REQ-DBSX-0003 and REQ-RUN-0206.

## Records pass 1

- D7. **The extension modules are outside the sc-runtime workspace.** sc-error-http, sc-error-cli and sc-error-py are each a self-contained crate folder with its own workspace, tests, README and `docs/` folder (ANC-011). They are not members of the REQ-RUN-0001 table, get no `boundaries/` manifest (REQ-RUN-0381 applies to members only), and are not in the shared-version release. Each is published at 0.2.0 on its own, before every sc-runtime crate that depends on it, and sc-error-ts is published to npm before sc-runtime-ui. Each module's records move into its folder's `docs/` in its wave-1 track. REQ-RUN-0702 and REQ-RUN-0394–0396 state this. REQ-RUN-0373 is a closed 0.7.0 record and stays as it is.
- D8. **The storage error path follows the records.** REQ-STO-0004 and REQ-DBSQ-0028 have adapters return `sc_error::Error`, so the plan's "generated enum on the hot path, convert at the edge" is withdrawn. "The edge" means `?` into `sc_error::Error`; there is no mapping code (ANC-002). The writer's benchmark run in the db-sqlite track still guards the hot path (ADR-HXB-0002).
- D9. **Retry** follows REQ-STO-0112, REQ-STO-0113 and REQ-DBSX-0007: `StorageError::retryable()` stays as a method on the generated enum, and it is true for a conflict and for a pool deadline. The plan's "Conflict-only, 5 attempts" citation is withdrawn.
- D10. **`Envelope::into_result` returns `Result<T, ErrorDocument>`.** A client cannot rebuild an `sc_error::Error` from a document, because sc-error 0.2.0 has no Deserialize. NFR-CMD-0012 lists it as an allowed `Result`-returning function, and NFR-RUN-0009's error rule admits `ErrorDocument` for functions that parse the wire form.
- D11. **sc-command declares its own codes with `error_codes!`** (ADR-RUN-0006). ADR-CMD-0002's "no sc-command error enum" is amended. sc-command supplies its own five-entry class-to-status table (REQ-CMD-0022) to sc-error-http.
- D12. **Edges.** sc-config-py → sc-error-py and sc-script → sc-error-py are added to REQ-RUN-0005 and ADR-RUN-0003, and sc-error is added to sc-invoke's row. sc-runtime builds its failure envelopes through sc-command and takes no direct sc-error-http edge, so the plan's "via sc-error-http" item is withdrawn. sc-runtime-desktop keeps the exit-code behaviour of REQ-DSK-0003 and takes no sc-error-cli edge: no record requires it (default 13), so the plan item is withdrawn.
- D13. **Codes.** `APP.INVALID_NAME` stays with sc-transport, and sc-config's duplicate becomes `CONFIG.INVALID_NAME`. The `StoresFailed` code is `RUNTIME.STORES_FAILED`. The host-rejection code `RUNTIME.HOST_REJECTED` has class `INVALID_INPUT` (400). `RUNTIME.REQUEST_TIMEOUT` and `RUNTIME.DRAIN_TIMEOUT` have class `UNAVAILABLE` (503).
- D14. **Script failures** (ANC-006): Python exceptions and Monty errors reach the caller as sc-error codes. Monty errors are sc-invoke codes, and a Python exception becomes an sc-error-py `ScError` with the script code and the exception text as its message. These rules go in a new sc-script record. sc-invoke and monty-invoke records are amended for `error_codes!`, and `Schedule.last_error` is stored as the sc-error/1 document.
- D15. **TypeScript generation** uses the standard tool `json-schema-to-typescript` on `schema/error-1.json`, which is not a code generator of our own (NFR-RUN-0204). NFR-RUN-0003's chosen-crate table gains rows for sc-error (errors), pyo3 (Python bindings) and json-schema-to-typescript (TS error type). The ext-ts item "code constants from each crate's Catalog" is withdrawn, because it would be a path into sc-runtime (ANC-011).
- D16. **Error-code documentation** (REQ-RUN-0714) is a committed Markdown list for each crate, written by the crate's developer. A test compares it with the crate's sc-error Catalog. This is a drift check, not a generator.
- D17. **Generated-project TypeScript:** types still come from `api/openapi.json` (REQ-RUN-0335), whose `ScError` component (REQ-CMD-0013) describes the error. The npm package's own `src` imports `ScError` from sc-error-ts (REQ-UI-0002), and its generated envelope file may contain the structurally equal schema type.
- D18. **sc-runtime-db-sqlite stays unpublished** (REQ-RUN-0706). The phase-m amendment to REQ-RUN-0395 is corrected.
- D19. **sc-error is a runtime dependency**, not a tool package (REQ-RUN-0382).
- D20. **NFR-RUN-0009 criterion 5** (no hand-written `…Error` types) covers sc-runtime workspace members only. The extension modules (D7), including sc-error-py's `ScError` value class, are outside it.
- D21. **REQ-STO-0106:** the enum generated by `error_codes!` is exempt from the rule against macro-generated public items, and carries its record attribute on the macro call if sc-lint can see it there.
- D22. **Public API snapshots (corrected 2026-12-27).** ADR-RUN-0024 is Proposed, but CI (`.github/workflows/public-api.yml`) checks `docs/api/<crate>.txt` on every pull request, and landing needs CI green. Every crate track updates its own snapshot in the same change as its public error type change.

## Pass 1, leaf-record agent questions

- D23: 65 pre-existing records fail Raptor import and so miss the automated cross-record comparison. For records untouched by phase m, a text search for the changed terms counts as the comparison; the import failures are filed as a separate bug, not phase-m work.
- D24: REQ-CFG-0004 statement 1 duplicates accepted REQ-CFG-0009 statement 3. REQ-CFG-0009 keeps the rule; REQ-CFG-0004 drops statement 1 and cites REQ-CFG-0009.
- D25: the four touched records without statement lists (NFR-TRN-0001, REQ-CFG-0001, REQ-CFG-0002, NFR-CFGPY-0001) are split by concern as the agent proposed (NFR-TRN-0001 → +NFR-TRN-0007, +NFR-TRN-0008; the CFG and CFGPY splits take the next free ids), per the standing Raptor/Jev rule.
- D26: pass 1 had findings, but passes 2 and 3 are already poured, so no repour now (`sc-compose bead repour` also fails: "formula ... not found in search paths"). The plan adds pass 4 only if pass 3 still has findings.

## Pass 2

- D27: the generated schema crate owns the store's `error_codes!` enum (StoreError); REQ-RUN-0308 follows ADR-RUN-0301 (seven codes incl. Membership, OpenConfig/StoreTarget constructors).
- D28: NFR-RUN-0009 requires at most one `error_codes!` invocation per published crate; a crate whose errors are another crate's codes (monty-invoke, sc-runtime-db-sqlite) declares none.
- D29: an operation failure under `--json` is an envelope on stdout (REQ-RUN-0202); sc-error-cli writes the bare sc-error/1 document to stderr only for errors outside an operation (argument, connection-setup). REQ-SEC-0003 is aligned.
- D30: a Proposed record listed on a track binds that track's work this phase (unlike Deprecated/Deferred, D6).
- D31: sc-runtime needs no sc-error-http dependency (D12 stands); NFR-RT-0003 is correct without it.
- D32: REQ-CFG-0003, REQ-CFG-0005, REQ-CFG-0006 and REQ-STO-0104 are split by concern as proposed in pass 2 (next free ids), per the standing Raptor/Jev rule. sc-script's failure code is the SCRIPT.* row of the `Script` variant of ScriptError (REQ-SCR-0019). The lock in ADR-TRN-0006 uses std `File::try_lock`; no new dependency.

## Pass 3

- D28 stands: sc-runtime-db-sqlite declares no error_codes! enum; ADR-RUN-0012 point 5 and the db-sqlite plan item are corrected to sc-storage codes.
- D33: one pull-request workflow, `.github/workflows/sc-error-ext.yml`, runs each extension module's tests from its own folder (the modules are outside the sc-runtime workspace, D7); each ext track owns its job in it. REQ-SEH-0006, REQ-SEC-0004, REQ-SEP-0004 and REQ-SET-0004 state it.
- D34: REQ-RUN-0375's `boundaries/` row covers workspace members of the REQ-RUN-0001 table only (D7).
- D35: ConfigError variants that keep lists in details (D2) still render them in Display; REQ-CFG-0022 says Display contains the field path/variable, or the details lists for Deserialize and AmbiguousFile.
- D36: REQ-CFG-0010 and REQ-CFG-0007 are split by concern (next free REQ-CFG ids); a new NFR-CRON record holds sc-cron's third-party dependency list including sc-error >=0.2.0, and REQ-RUN-0005 points to it.
- D37: ScriptError::Script (SCRIPT.FAILED) has class INTERNAL; Busy, Timeout and ShutDown are UNAVAILABLE (REQ-SCR-0019).

## Pass 4

- D38: the generated `service` crate keeps its `sc-command` edge only if its source uses an `sc-command` item other than `OpError`; otherwise the edge leaves REQ-RUN-0354. REQ-RUN-0201 drops "for the operation registration" (registration is in `daemon`, REQ-RUN-0302).
- D39 (refines D29): a failure while running a chosen operation, including a transport failure such as DAEMON.NOT_RUNNING, is an operation failure: under `--json` it is an envelope on stdout. Only argument errors and errors before an operation is chosen go to stderr as the bare document. ADR-TRN-0003 and REQ-TRN-0006 say so.
- D40: callers recognise a down daemon by the generated `TransportError` code, never by comparing the string "DAEMON.NOT_RUNNING"; REQ-TRN-0006 states it with a source-search criterion.
- D41: for crates with no record holding a third-party dependency list (sc-storage, sc-runtime-db-sqlite, sc-runtime-db-sqlx, sc-invoke, monty-invoke, sc-script, sc-runtime-desktop), REQ-RUN-0005 takes the list as the crate's third-party [dependencies] at the phase base commit plus sc-error (REQ-RUN-0708); split ids that keep part of their content stay on their tracks.
- D42: template CI resolves every sc-runtime crate a generated project depends on directly (incl. sc-storage, the db crates, sc-cron, sc-error-cli) from the checkout under test; REQ-RUN-0369 states it.
- D43: REQ-RUN-0308 follows the current REQ-SCR-0002/0011 (scripts make no store calls): its named-custom-query exception and those citations are removed.

## Wave 1 design

- D44 (S1): `error_codes!` rejects a code row and a class with the same name. sc-storage keeps class `CONFLICT` (HTTP 409 through sc-error-http) and renames the variant to `StorageError::WriteConflict` (code `STO.CONFLICT` unchanged); REQ-STO-0113 and every record naming `StorageError::Conflict` are amended. The UNAVAILABLE row is `StoreUnavailable`.
- D45 (I1): a process killed by a signal is its own row `InvokeError::Killed` (code `INVOKE.KILLED`, class UNAVAILABLE); `Exited` always carries the exit code as a detail. Records naming `Exited { code: None }` are amended.
- D46: the other wave-1 OPEN items take the design's recommendation: C1 sc-command owns shared class descriptions, other crates copy them and a test compares; H1 `http::Response<String>`; H2 severity `String`; L1 no hint prefix; Y1 `from_json(text) -> ScError` returning an ERR_ARGUMENT value; T1 hand-written guard plus a dev-only ajv agreement test; M1 ENVELOPE.DISCRIMINANT is INVALID_INPUT; M2 enum `CommandError`; M3 hint texts as written; M4 remove the `&str` code constants, keep ENVELOPE_VERSION; M5 sc-command re-exports ErrorDocument; S2 record attribute only if it compiles; I2 classes as tabled; I3 `Schedule.last_error: Option<serde_json::Value>`.
- D47 (P2): sc-error-py depends on serde_json >=1 for from_json (sc-error has no parser); NFR-RUN-0003 and the sc-error-py dependency record list it. Bad input uses `sc_error::Error::argument`. The TS package exports `type ScError = ScError1ErrorDocument` (schema copied verbatim).
- D48 (P5): REQ-INV-0006 splits by concern: REQ-INV-0006 keeps result kind (Exited{code} on non-zero exit, Killed on signal, ProcessInvoker MUST NOT return Panicked); new REQ-INV-0011 holds message content (child stderr text, at most 4,096 bytes, valid UTF-8). Both stay on the sc-invoke track.
- D49 (P1, prototype ca80783): sc-error-http uses serde_json with features preserve_order and float_roundtrip; ErrorDocument::to_json serializes with a private serde_json Formatter (\u0008/\u000c escapes, `{:?}` floats) and is the only serialization byte-equal to Error::to_json; other serializations of the struct are semantically equal JSON.
- D50 (prototype c277710): the root [workspace] excludes crates/sc-error-http, crates/sc-error-cli and crates/sc-error-py (an in-tree path dependency otherwise clashes with their own [workspace]); the sc-command track owns the edit; CI runs cargo test in each ext folder.
- D51 (P4, prototype c277710): sc-command's OpenAPI ScError component uses anyOf for cause items, the non-document branch closed with additionalProperties: false (utoipa 6 drops `not`; oneOf rejects nested documents). The component is stricter than error-1.json on unknown keys in non-document causes; a test validates a real nested ErrorDocument against it.
- D52 (P5): a signal sent by the termination path (REQ-INV-0007, timeout or cancel) yields TimedOut or Cancelled; REQ-INV-0006's Killed applies only to signals the termination path did not send.
- D53 (P6): error_codes! derives Clone, Copy, Debug, PartialEq only; RuntimeError gets a hand-written `impl Eq for RuntimeError<'_>` beside the generated enum (REQ-RT-0044); its params stay Eq types (no f64). REQ-RT-0044's implementation notes say so.
- D54 (P6): after drain expiry a signal-initiated run() returns Ok(()) (REQ-RT-0025, REQ-RT-0027 and its real-I/O test); REQ-RT-0007's ServeFailed row drops "or the graceful-drain backstop expired" and REQ-RT-0010's rationale says drain expiry answers RUNTIME.DRAIN_TIMEOUT and run returns Ok(()).
- D55 (P6): the generated schema crate's StoreError declares classes NOT_FOUND, CONFLICT, UNAVAILABLE (sc-command's status table); its colliding rows are renamed, wire codes unchanged: NotFound -> RowNotFound, Conflict -> StoreConflict, Unavailable -> StoreUnavailable (D44 pattern). ADR-RUN-0301 and REQ-RUN-0308 use these names.
- D56 (P6): NFR-RUN-0003 gains the row "JSON Schema validation in sc-error-ts tests (dev only) | ajv 8" (D46 T1).
- D57 (P6): sc-runtime-db-sqlite stays unpublished (D18, REQ-RUN-0706), so it leaves the published-crate lists of REQ-RUN-0002, REQ-RUN-0003, NFR-RUN-0009, ADR-RUN-0006 and the architecture.md system shape/layer table; rules meant to cover every library crate (ADR-RUN-0006 point 1, NFR-RUN-0009) say "every sc-runtime library crate". REQ-RUN-0002 goes on the template track.
- D58 (P6): REQ-RUN-0709 and ADR-RUN-0303 follow D29/D39: sc-error-cli renders to stderr only errors outside an operation (argument errors, errors before an operation is chosen); an operation failure under --json is the stdout envelope. REQ-RUN-0309 goes on the template track.
- D59 (P6): ADR-RUN-0303 moves to version 1.0.0 (Raptor rejects two-digit version parts; P3 bug filed). ADR-RUN-0307, touched by D55, gets a full repair (standing rule: touched records become Raptor-compatible): version 1.0.0, rationale from the ADR-RUN-0301 upsert contract, Amends in the body; Jev quality only.
- D60 (owner, 2026-12-27): sc-error has moved to the randlee/sc-error repository and publishes 0.2.1 (bug fixes). The four extension tracks (ext-http, ext-cli, ext-py, ext-ts) are written directly in randlee/sc-error (crates/sc-error-http, crates/sc-error-cli, crates/sc-error-py, packages/sc-error-ts; that repo's CI), published at the sc-error version (ANC-011), before their sc-runtime dependents. sc-runtime depends on them from crates.io/npm. Supersedes D7's in-tree location, D33's sc-error-ext.yml and D50's workspace exclude. wave-1.md sections 1-4 designs and prototypes 5c5fe3a, f7f4eee, ca80783 apply unchanged apart from location. The module records under docs/sc-error-{http,cli,py,ts}/ are copied into each module's docs/ in sc-error and stay as reference here.
- D61 (owner reset, 2026-12-27): records passes stop after pass 6 (all its findings fixed: 9e9a2bb, 707e832, a62d7fc). Waves 2-3 are mechanical refactors: their sprint beads carry the records, decisions and call-site lists (docs/plans/phase-m/callsites/) instead of separate wave-2/wave-3 design documents. Sprint beads run-phase-m.4..22, one per track.
- D62 (run-e4af): the extension modules take the sc-error version (ANC-011 "Use same version as sc-error"): 0.2.1 now that sc-error publishes 0.2.1; their sc-error dependency floor stays >=0.2.0. Records that say 0.2.0 for the extension modules (REQ-SEH/SEC/SEP/SET-0001, REQ-RUN-0394..0396, REQ-RUN-0702 and plan items) say "the sc-error release version, 0.2.1".
- D63 (run-l1ac): no dependency waits on sc-error 0.2.1. The extension crates depend on sc-error ">=0.2.0" (D62), which resolves to the published 0.2.0 for lockfiles and CI; drop any local [patch]. sc-error 0.2.1 is published by the owner from randlee/sc-error when ready; the floor stays >=0.2.0 and lockfiles pick 0.2.1 up on update. Extension crates still publish at version 0.2.1 (D62).
- D64 (owner, 2026-12-27): randlee/sc-error develop holds 0.2.1 as a Cargo workspace (members crates/sc-error, crates/sc-error-macros; workspace.package version 0.2.1). Extension work is done on /sc-git-worktree branches off sc-error develop. sc-error-http, sc-error-cli and sc-error-py join that workspace as members (version.workspace = true, so they ship at the sc-error version, ANC-011) and depend on sc-error by `{ path = "../sc-error", version = ">=0.2.0" }`; sc-error-ts sits in packages/sc-error-ts with its own npm package. Supersedes the "own workspace" items of wave-1.md sections 1-3 and D63 [patch] advice; no crates.io wait.
- D65 (run-x21l): inside randlee/sc-error the extension crates follow that repo's version-sync rule: sc-error is a [workspace.dependencies] entry `{ path = "crates/sc-error", version = "0.2.1" }` used as `sc-error.workspace = true`, the same lockstep form sc-error-macros uses. Replaces D64's ">=0.2.0" for the in-repo dependency; sc-runtime crates keep their ">=0.2.0" floor on sc-error.
- D66 (run-x21l): in randlee/sc-error, the sc-error boundary manifest (BOUNDARY-ScError) lists sc-error-http, sc-error-cli and sc-error-py in allowed_dependents, and each extension crate gets its own boundary manifest in that repo's boundaries/ folder per its convention (allowed_dependencies: sc-error plus its third-party deps). Owned by each extension track; the first to land adds the allowed_dependents entries for all three.
- D67 (fenix@atm-dev request): sc-error-py result helpers are not in run-phase-m.6 (no record). atm-core may contribute them to randlee/sc-error after run-phase-m.6 lands, under a new record REQ-SEP-0005 written with req-author first. Shape: return union T | ScError; a sealed extension trait `IntoPyReturn` on `Result<T, E> where T: IntoPyObject, E: Into<sc_error::Error>` with `fn into_py_return(self, py) -> PyResult<PyObject>` (Ok -> T, Err -> ScError, PyErr only if building the object fails); a test helper `assert_sc_error(obj, code, class_)` behind a `testing` feature. No attribute macro: `.into_py_return(py)` keeps each function a one-liner; a macro needs a later record and an observed need.
- D68 (runs, .17): sc-transport keeps its public TransportCause and attaches it as the sc_error::Error source (ADR-TRN-0001); that satisfies D2 ("an underlying error is the source"). The original typed reqwest/io error is not required as the source; TransportCause keeps the existing cause text. The generated TransportError holds only plain detail/endpoint/status/preview values.
- D69 (runs, .17 ripple): until run-phase-m.18 converts RuntimeError, sc-runtime holds the transport failure in a private newtype TransportFailure(sc_error::Error) with Eq by comparing to_json(), transport() returns &sc_error::Error, and the shared error is the std::error::Error source. Temporary bridge: run-phase-m.18 deletes it when RuntimeError becomes the generated enum (D53).

## D70 — Resolving unpublished sc-error 0.2.1 / sc-error-py (run-phase-m.26)

sc-runtime keeps crates.io version requirements (sc-error >=0.2.0 per D63/D65; sc-error-py "0.2.1") and resolves them through a root `[patch.crates-io]` git override of randlee/sc-error pinned to an exact `rev` (the sc-error develop commit after sc-error #3 merges; never a branch), so Cargo.lock is reproducible. A removal bead deletes the override once D62's crates.io publish of sc-error 0.2.1 and the extensions lands. Rejected: plain git deps (would have to rewrite every manifest at publish); publish-first (delays .15 and later on an outside release).

**D70 amendment (2026-12-27):** run-phase-m.26 said sc-error 0.2.1 was unpublished; crates.io shows sc-error and sc-error-macros 0.2.1 published. Only sc-error-py/-http/-cli are missing. The override still covers sc-error as well as sc-error-py, because a git sc-error-py resolves its sc-error from the same git source; patching sc-error-py alone would build two distinct sc_error crates and their Error types would not match. Override sc-error-py only once it can depend on crates.io sc-error; run-phase-m.27 removes the override as soon as sc-error-py 0.2.1 is published, which needs no new sc-error release.

## D71 — sc-config return type and re-export (run-lead 2026-12-27)

- REQ-CFG-0001/0002/0007 change `Result<T, ConfigError>` to `Result<T, sc_error::Error>`, the error's code being a `ConfigError` variant (NFR-CFG-0005, NFR-RUN-0009; same pattern as sc-command REQ-CMD-0003). Repaired by req-author, Jev quality only.
- `pub use sc_error::Error` in sc-config is refused: ANC-005 ("no wrapper or re-export") and REQ-RUN-0713 forbid any published crate re-exporting sc-error. Template crates keep a direct sc-error dependency.
- Noted: run-lead's deny.toml allow-git for https://github.com/randlee/sc-error only follows from D70 and is removed with run-phase-m.27.

## D72 — Box the envelope's ErrorDocument (run-lead, runl .8)

Option (a). `Envelope::Failure` holds `error: Box<ErrorDocument>` and `Envelope::into_result` returns `Result<T, Box<ErrorDocument>>`; `Envelope::error()` still returns `Option<&ErrorDocument>`. The ~240-byte document otherwise trips clippy `large_enum_variant`/`result_large_err` under -D warnings, and suppression is refused. The wire shape and every MUST of REQ-CMD-0001/0002/0019 are unchanged; only the implementation notes and the D10 signature text move. Rejected: (b) shrinking ErrorDocument in sc-error (cross-repo, re-pin, and the size comes from its required fields); (c) other shapes give no benefit over a Box. Amends D10.

## D73 — sc-runtime-db-sqlite stays published (supersedes D18, D57)

Option (a). crates.io already has sc-runtime-db-sqlite 0.8.0, and template/Cargo.toml:32, workspace.template.toml:27, template/crates/store-sqlite and cli depend on it; the release tooling publishes all 13 crates in order. D18 and D57 were wrong: REQ-RUN-0706 (docs/staging/REQ-RUN-0706) keeps sc-runtime-db-sqlite unpublished only for the historical 0.1.1 release; it does not govern later releases, and the crate was published from 0.5.0. sc-runtime-db-sqlite returns to the published-crate lists of REQ-RUN-0002, REQ-RUN-0003, NFR-RUN-0009, ADR-RUN-0006, the REQ-RUN-0395 amendment and architecture.md; the D57 wording "every sc-runtime library crate" stays. apyr's .11 does NOT set publish = false; release/ and publish-policy stay as on develop.

## D74 — REQ-MINV-0008 timeout criterion made deterministic (run-phase-m.30)

The 1 ms wall-clock timeout on an infinite loop is replaced: a test calls `MontyInvoker::invoke_value` with a deadline that has already expired (or a zero turn/step budget) on a script that would otherwise run, and asserts the returned error has the code of `InvokeError::TimedOut`. No wall-clock duration, sleep or load assumption. The MUST statement is unchanged. Required by the owner's no-flaky-tests rule.

**D74 amendment:** invoke_value has no deadline or turn-budget parameter and rejects timeouts under 1 ms, so the criterion uses the controlled-clock option: paused tokio clock, script awaits a never-completing async host function, the test advances the clock past the job timeout, asserts InvokeError::TimedOut (REQ-MINV-0008 1.1.0, 6d6e6a5).

## D75 — npm source for unpublished @synaptic-canvas/sc-error 0.2.1 (run-phase-m.31)

Option (b): `npm pack` packages/sc-error-ts at randlee/sc-error rev 02d2d76 (the D70 rev) and commit the .tgz under the npm-ui tree as a `file:` dependency, with its integrity hash in the lockfile. The version requirement stays 0.2.1. Rejected: (a) git subdirectory dependencies are poorly supported by npm and need a build at install time; (c) publishing is a release action outside this phase's control and would block .21. The publish of sc-error-ts is the trigger to remove the tarball and switch to the registry (removal bead filed alongside run-phase-m.27). A generated app must not be released while it references the vendored tarball.

## D76 — One sc-error/1 validator (run-phase-m.33, wave-1 F3+F4)

- Rust: sc-error-http owns the only validator (`ErrorDocument` deserialization goes through it: schema == "sc-error/1", code pattern, severity enum, cause shape). sc_command::Envelope decoding uses it.
- Python: sc-error-py depends on sc-error-http (workspace dependency, version 0.2.1) and calls that validator; its own valid_document/valid_code/valid_cause are deleted. REQ-SEP-0001 gains the dependency; the sc-error-py boundary manifest gains the edge. Still no sc-runtime dependency.
- TypeScript: replaces the hand-written guard (amends D46 T1) with an ajv standalone guard generated at build time from schema/error-1.json. The generated module MUST import nothing at runtime (inline any ajv runtime helpers), so REQ-SET-0001's self-contained package holds; ajv stays a dev dependency. The build's stale check (REQ-SET-0003) covers the generated guard too. The dev-only ajv agreement test is no longer needed and is removed.

## D77 — REQ-CMD-0009 hints: call-site hints, then the row hint (finding .41)

sc-error-macros accepts exactly one literal hint per error_codes! row. sc-error (src/error.rs:361-368, documented :212, tested tests/envelope.rs:54) orders a document's hints as each `with_hint` hint in call order, then the row hint last. REQ-CMD-0009's MUST and AC follow sc-error. AC: code declared with row hint `retry`, failure built with `.with_hint("run my-app daemon start")`, envelope serialised, `error.hints` equals ["run my-app daemon start", "retry"]. (Corrected the same day: the first wording had the order reversed.)

## D78 — sc-error release target moves to 0.2.2 (run-phase-m.60)

sc-command uses `sc_error::ERROR_SCHEMA` (REQ-SER-0001, added at sc-error da4f07e), which published 0.2.1 lacks. Adding a public constant is backward compatible, so the release is 0.2.2, not 0.3.0. The whole randlee/sc-error workspace (sc-error-macros, sc-error, sc-error-http, sc-error-cli, sc-error-py) and `@synaptic-canvas/sc-error` move to 0.2.2 in lockstep (D64/D65 workspace version and `[workspace.dependencies] sc-error = { path, version = "0.2.2" }`). sc-runtime's `sc-error` requirement becomes `>=0.2.2` for every published crate (REQ-RUN-0708), and each extension requirement is `0.2.2`. Supersedes the 0.2.1 target of D62/D65.
- D70/.27: the `[patch.crates-io]` override stays until all of sc-error, -py, -http, -cli 0.2.2 are on crates.io; its rev follows the wave's sc-error head.
- D75/.32: the vendored tarball is replaced by `@synaptic-canvas/sc-error` 0.2.2 from npm.
- Publish order (Rand): 1 sc-error-macros 0.2.2, 2 sc-error 0.2.2, 3 sc-error-http 0.2.2, 4 sc-error-cli 0.2.2, 5 sc-error-py 0.2.2 (crates.io), 6 @synaptic-canvas/sc-error 0.2.2 (npm); then the sc-runtime release (.27 and .32 land first).

## D79 — atm-core (fenix) review of sc-error wave/phase-m-1 @ 34cb5b3

1. sc-error-py `pyo3 = "0.30.1"` stays: in Cargo that is `^0.30.1`, which already accepts every 0.30.x. A `>=0.30` floor would admit 0.31, a breaking pyo3 minor, and pyo3-ffi links one Python per graph. atm-core's block is its own 0.29 → 0.30 move (its phase bx).
2. No caller default status in sc-error-http now; unmapped class stays 500. atm-core maps every class (non-blocking). Revisit if a second consumer needs it.
3. Class-only mapping stays (REQ-SEH-0002, REQ-SEC-0002); per-code overrides only on a concrete case.
4. No serde/Eq on `sc_error::Error`: deliberate (sc-error design; wire form is ErrorDocument in sc-error-http).
5. Accepted: sc-error CI builds sc-error-py once with pyo3 `abi3-py311` to prove abi3 works (bead filed, wave 2).
6. D67 helpers (IntoPyReturn, assert_sc_error, REQ-SEP-0005) remain open for atm-core to contribute after .6; not in 0.2.2.

## D80 — Shared-library requests from atm-core (fenix follow-up; Rand asked for them)

Accepted for sc-error 0.2.2 (wave 2, before the D78 publish), each as a record and a bead:
- REQ-SER-0002: `Error::is(code)` (true when the error's code equals the given generated code) and `Error::class_is(class)`. No PartialEq on Error (unchanged).
- REQ-SER-0003: optional `serde` cargo feature on sc-error: `Serialize for Error` writes exactly the sc-error/1 document `to_json` writes. Deserialize is declined: an Error holds static codes that cannot be rebuilt from text; consumers that read documents use sc-error-http's `ErrorDocument`.
- REQ-SEH-0007: the class→status table takes a caller default status for unmapped classes; without one it stays 500 (D79 item 2 reversed on Rand's request).
- REQ-SEC-0005: sc-error-cli helper that renders the error (text or --json, as `report`) and returns `std::process::ExitCode` from the class→exit table.
Unchanged from D79: pyo3 stays `0.30.1` (caret already admits 0.30.x); class-only mapping; abi3 CI build is run-phase-m.62.

## D81 — fenix review of D80 APIs (run-phase-m.73)

fenix@atm-dev reviewed sc-error wave/phase-m-2 @ f491c54: no blocking gaps for atm-core. Rulings on the non-blocking notes:
1. Serialize goes through `serde_json::Value`, so keys come out sorted and f64 details can drift; REQ-SER-0003 says it writes exactly what `to_json` writes, so this is a defect. Fix before the 0.2.2 publish: serialize in `to_json` order with float round-trip (enable `preserve_order` and `float_roundtrip` on the optional serde_json, or serialize from the fields), and test byte equality with `to_json`, including a non-integer f64 detail.
2. Same bead adds a test with Error as a field of a `#[derive(Serialize)]` struct.
3. `report_exit` writing stderr is as specified; consumers that render themselves use `exit_code` + `ExitCode::from`. No change.

## D82 — sc-error-py serde_json requirement is caret "1" (run-phase-m.77 F3)

REQ-SEP-0001 said `serde_json` `>=1`, which admits an untested serde_json 2. The hexide finding (F3) is right: declare `serde_json = "1"` (caret, major-capped), as pyo3 stays caret under D79. REQ-SEP-0001 is amended to the requirement `1` (`^1`). F4 (private Rust fields, Python getters kept) needs no record change.

## D83 — wave-2 record findings (.84 F1, .85 F3/F4)

1. .85 F3 (REQ-SET-0001 at 0.2.1): already amended to 0.2.2 under D78 (61838ab, PR #560); sc-error copy synced in randlee/sc-error#7. No new work.
2. .85 F4: `docs/framework-charter.md` "Actionable errors" row names the removed `OpError` and transport `ErrorCode`. Updated to `sc_error::Error` codes declared with `error_codes!` and the sc-error/1 document (charter is not a REQ/NFR/ADR record).
3. .84 F1: `sc_runtime::codes` stays public: consumers need its code constants to match errors with `Error::is` (REQ-SER-0002). The facade record (docs/sc-runtime/requirements.md, success criterion 2 and the public-surface table) is amended to list `codes` as the generated code-constant module.

## D84 — sc-cron codes and outcome kind (.86 F4/F5)

1. F4: sc-cron's `INVALID_INPUT` class duplicates sc-error's standard `ARGUMENT`; redeclare `ARGUMENT` (same wire name, so it equals the standard class) instead. `SCHEDULE_MISSING` and `CONFLICT` stay crate classes. REQ-CRON-0005 gains the wire-code table: CRON.INVALID_CRON → ARGUMENT, CRON.NOT_FOUND → SCHEDULE_MISSING, CRON.LIMIT_REACHED → CONFLICT, with their hints.
2. F5: REQ-CRON-0110 requires the "outcome kind" in each All-level event but does not fix its spelling. Approved: log `error.code().wire()` for every error and delete the hand-written variant table.

## D85 — sc-runtime-ui re-exports ScError (.85 F5)

`Envelope`'s failure carries `ScError`, so sc-runtime-ui keeps the type-only re-export `export type { ScError }`: a UI consumer needs no second import to name its envelope's error. REQ-UI-0002 is amended to state it. The OpError→ScError rename goes in the phase-m upgrade notes (required by docs/requirements.md:3073) as part of .85's code fix; no record change for that.

## D86 — sc-runtime-desktop public codes (.87 F2)

Same rule as D83 item 3: `sc_runtime_desktop::codes` stays public so consumers can match `DESKTOP.*` errors with `Error::is`; the root re-export `pub use codes::DesktopError` is dropped (no consumer). The two statements go in a new record REQ-DSK-0007 (REQ-DSK-0002 is at the four-statement limit); REQ-DSK-0002 only links to it.

## D87 — sc-script codes (.88 F1/F2/F3/F4/F8), with hex-arch-1

1. F2: the Monty runner's own timeout and cancel paths (before and around the invocation) return `monty_invoke::codes::TIMED_OUT` / `CANCELLED`, so one Monty condition has one code. SCRIPT.TIMEOUT and SCRIPT.CANCELLED are Python-runner codes only.
2. F1: REQ-SCR-0019 gains rows for SCRIPT.CANCELLED (Python call cancelled, UNAVAILABLE) and SCRIPT.SOURCE (script file cannot be loaded, both runners).
3. F4: SCRIPT.SOURCE takes sc-error's standard class `IO` (redeclared), not UNAVAILABLE.
4. F3: a new code SCRIPT.INVALID_INPUT, standard class `ARGUMENT`, for caller and configuration errors: input not a JSON object, endpoint of the wrong kind, thread count over the limit. SCRIPT.FAILED (INTERNAL) keeps the script's own failures: exception raised, non-JSON output, NUL byte in source, thread spawn failure; its "used when" is widened to say so.
5. F8: REQ-SCR-0014 states that a Monty call in flight when `shutdown()` is called ends with INVOKE.CANCELLED, and calls made after it with SCRIPT.SHUT_DOWN. README says the same.

## D88 — sc-command status table maps ARGUMENT to 400 (.86, run-lead approved scope)

D84 moves sc-cron to the standard `ARGUMENT` class (and D87 adds SCRIPT.INVALID_INPUT with `ARGUMENT`), so without a row those errors would get 500 over HTTP. The sc-command class-to-status table gains `ARGUMENT` → 400; `INVALID_INPUT` → 400 stays for crates that still declare it. REQ-CMD-0022 is amended to six entries.

## D89 — CRON.NOT_FOUND uses class NOT_FOUND (amends D84; overrides hex-arch-1's SCHEDULE_MISSING → 404 row)

sc-command's status table must not name one crate's private classes. sc-cron declares `NOT_FOUND = ...` (same wire name as sc-command's table entry, so it maps to 404) in place of `SCHEDULE_MISSING`; `CONFLICT` already matches the table (409). REQ-CRON-0005's table changes CRON.NOT_FOUND's class to NOT_FOUND; REQ-CMD-0022 stays at six entries, with no SCHEDULE_MISSING row.

D89 amendment (run-phase-m.91): `error_codes!` forbids a class and a code with the same identifier. The sc-cron code is renamed `SCHEDULE_NOT_FOUND(id: i64) wire "CRON.NOT_FOUND"` (Rust items `codes::SCHEDULE_NOT_FOUND`, `codes::schedule_not_found`, `CronError::ScheduleNotFound`); the wire code `CRON.NOT_FOUND` is unchanged, and the class stays `NOT_FOUND`. sc-cron's codes module is new in phase m and unpublished, so no released API breaks. REQ-CRON-0005 names the Rust identifier only if it already does.

## D90 — template store errors (.94 F3/F4/F5/F8)

1. F3: the code follows D55: the rows are `RowNotFound`, `StoreConflict` and `Membership` (wire codes unchanged). No record change.
2. F4: store operations propagate sc-storage's `STO.*` errors unchanged (classify with `sc_storage::StorageError::of`, or by class with `Error::class_is`). `StoreUnavailable` / `STORE.UNAVAILABLE` and `StoreError::is_retryable` are deleted. REQ-RUN-0308 and ADR-RUN-0301 point 2 are amended to say so and drop `StoreUnavailable` from the code list.
3. F5: connect and migrate errors carry the driver's text with URL credentials redacted and attach no source, because the driver error can contain the connection URL. REQ-RUN-0308 and ADR-RUN-0301 replace "the driver error is the source" with this.
4. F8: ADR-RUN-0307 (docs/architecture.md:2717) names `StoreError` (declared with `sc_error::error_codes!`) in place of `StoreCode`.

## D91 — sc-error serde Serialize is a plain map; decision links (arch-comp review via hex-arch-1)

1. The RawValue-based Serialize fails inside internally tagged enums and leaks a private key under `#[serde(flatten)]` and in non-JSON formats (TOML). `Serialize for Error` writes a plain map with `to_json`'s keys, order and values (hex-arch-1's fix). REQ-SER-0003's first statement tightens from value equality to byte equality (`serde_json::to_string(&e) == e.to_json()`, per D81), and its criteria add: Error as a `#[derive(Serialize)]` field, under `#[serde(flatten)]`, inside an internally tagged enum, and serialized to TOML with no key outside the sc-error/1 document.
2. The sc-error records link this file by full URL (sc-runtime develop), since the copies in randlee/sc-error cannot resolve the relative path. Decisions stay in one place (sc-runtime); they are not copied.

## D92 — sc-error canonical JSON spelling, depth limit, CLI helpers (arch-comp review 2, .103)

1. One canonical spelling: serde_json's (ryu floats, serde_json string escapes). `Error::to_json`, `ErrorDocument::to_json`, sc-error-http's `json_text` and `Serialize for Error` all produce it, so D91's byte equality holds. Amends D49: the private Formatter's `{:?}` float spelling (and any escape that differs from serde_json's) is dropped. Wire bytes change only in those cases; the sc-error/1 wire is new in phase m and unpublished at 0.2.2.
2. One nesting-depth limit of 128 for `details` and `cause`, serde_json's default: `validate_document` and the `ErrorDocument` parse (and sc-error-py `from_json`) both reject a deeper document with the same error. REQ-SEH-0005's round trip is limited to documents sc-error writes within that limit; numbers beyond f64 precision and unknown top-level keys are outside it.
3. `exit_code_for_class` and `write_text_parts` stay public; REQ-SEC-0002 and REQ-SEC-0003 name them, with the generated CLI of REQ-RUN-0709 as their user (hex-arch-1's .78 F3 ruling).
4. Test gaps (arch-comp items 2, 4, 6: deep-error serialize case, nested-details round-trip test, ScError type-import test) are code work on the .103 fix, not record changes.

D92 addendum (.103, runs): serde_json does NOT become a default sc-error dependency: it pulls in serde, which REQ-SER-0003 forbids with the feature off. The core writer gets the canonical spelling without it: floats through `ryu` (the formatter serde_json itself uses; no dependencies), non-finite floats as serde_json writes them, and a hand-written string escaper matching serde_json (`\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, other controls below U+0020 as lowercase `\u00xx`). The writer is shared by `to_json` with and without the feature, so the spelling never depends on cfg. A test compares the core writer's output with serde_json's for the same values (floats incl. exponents, escapes) under `--features serde`. `Serialize for Error` stays feature-gated as a normal SerializeMap. No record change: no record limits core to zero dependencies.

D92 addendum 2 (.103, runs): serde_json 1.0.157 formats floats with `zmij`, not `ryu` (`1e20` → `1e+20` vs ryu's `1e20`). The core writer uses `zmij` (no dependencies) in place of `ryu`, as a normal dependency with a caret requirement on the version serde_json resolves to. The `--features serde` comparison test against serde_json stays the guard: if serde_json changes formatter, that test fails rather than the wire drifting silently.

## D93 — sc-error ADR-0001 wins: no new default dependency, value equality (withdraws D91 byte equality, D92 item 1 and both addenda)

sc-error ADR-0001 section 1 (accepted by Rand) says the default build depends only on `sc-error-macros`, and sc-error writes its JSON itself. D92's claim that no record limits core dependencies was wrong. So:
1. No `zmij`/`ryu`; `to_json`, `ErrorDocument::to_json` and `json_text` keep the 0.2.1 spelling (D49 stands). No published wire bytes change, so no changelog line is needed for spelling.
2. REQ-SER-0003 returns to value equality: `serde_json::to_value(&error)` equals the value parsed from `to_json()`. The plain-map `Serialize` and its tests stay (derive field, flatten, internally tagged enum, 130-level nesting, TOML with no private key; a null detail makes TOML fail, as TOML has no null, which the rustdoc names).
3. REQ-SER-0003 states the real manifest: the `serde` feature enables the optional `serde` dependency only; `serde_json` is a dev-dependency.
4. D92 items 2-4 (depth limit 128, CLI helpers named, test gaps) stand.
5. For the owner: ADR-0001 section 1 still describes `Serialize` as passing on `to_json`'s text, with the flatten/tagged/depth "known gap"; the plain map closes that gap. Updating the ADR text is Rand's.

D92 item 2 note (.105, runs): sc-error-http may enable serde_json's `unbounded_depth` feature, used only to call `disable_recursion_limit` after an iterative preflight has checked every fragment to depth ≤128 (one private constant; Python delegates to sc-error-http). No record lists sc-error-http's serde_json features, so no record change.

D93 approved by Rand (2026-12-28): no new default dependency in sc-error, value equality for Serialize, 0.2.1 spelling kept. arch-comp's hold on publishing 0.2.2 pending this answer is released.

D94 (2026-12-28, Rand via arch-comp): "sc-error and sc-error-macro and all the other sc-error-* should be version pinned.  they always release together". sc-error#18 sets `=0.2.2` in that workspace's `[workspace.dependencies]`. The REQ-SEH/SEC/SEP acceptance criteria change only the literal `^0.2.2` to `=0.2.2`; the wording already passed Jev, so there is no new Jev run. sc-runtime's copies are byte-identical to sc-error develop. sc-runtime crates keep their `>=0.2.0` floor. This supersedes D82's caret only for sc-error's own workspace crates.

D95 (2026-12-28, fenix@atm-dev defect report): a library must not change serde_json for the whole consumer workspace. Cargo merges features across a workspace, so the `preserve_order`, `float_roundtrip` and `unbounded_depth` features that sc-error-http turns on also apply to every other serde_json user in the consumer's build. In atm-core, preserve_order switched every `Map` to IndexMap: CLI `--json` and stored JSON changed key order, and types grew in size. sc-error-http 0.2.3 therefore turns on no serde_json feature that changes behaviour for the whole build. `raw_value` is allowed: it only adds `RawValue` and changes nothing else. The crate keeps the wire order and exact number text of `details` and `cause` itself, by passing them through as `RawValue` or with a private ordered type, never through `serde_json::Map` or `Value`. The 128-level depth limit is checked by the existing iterative preflight and then parsed without `disable_recursion_limit`, or by its own iterative parser. This narrows D49 and D92's `unbounded_depth` note for sc-error-http. sc-error's dev-only `float_roundtrip` (D93) stays: dev-dependencies never reach consumers. No record names these features, so no record changes; REQ-SEH and REQ-SER output obligations are unchanged. A test is required: it builds sc-error-http's dependency tree as a consumer would and asserts `serde_json` has none of `preserve_order`, `float_roundtrip` or `unbounded_depth`, using `cargo tree -e features`.

D95 amendment (2026-12-28, arch-comp review): (2) The output is never serialized through `RawValue`, because it breaks under flatten, internally tagged enums and TOML (the .103 fault). Output goes through an ordered type that serializes as plain maps; reuse `sc_error::Field` (ordered object, i64, u64, finite f64) before writing a new one. `RawValue` is used for reading only. (3) serde_json's own limit refuses 128 containers, so the depth limit of exactly 128 (REQ-SEH-0005) is enforced by the crate's own iterative reading, level by level through `RawValue`. (4) Floats are read from their raw text with `str::parse::<f64>`. (5) Tests: `cargo test -p sc-error-http` alone. A consumer crate outside the workspace checks key order, exact floats, depth 128/129 and byte equality with `to_json`. The feature check uses `cargo tree -e features,normal`. (6) sc-error-py changes only its version; all crates move together under D94's pins. (1) The public field types `ErrorDocument.details: Value` and `.cause: Vec<Value>` cannot hold order or exact numbers once the features are gone. Changing them breaks ADR-0001 section 2 ("0.2.x only adds"), so the release version is the owner's call.

D95 second amendment (2026-12-28, arch-comp contract): D95's "exact number text" is withdrawn. No record requires it, and 0.2.2 never kept number spelling. If Rand allows the type change, the fields become `details: sc_error::Field` (always an object) and `cause: Vec<Field>`. Numbers are read from the raw text in this order: u64 → UInt; negative i64 → Int; finite f64 → Float; otherwise refused. From<&Error> turns every non-negative Int into UInt at every level. Reading is one function on `&RawValue`, and `check_depth` is the only place the 128 limit is enforced. Serialization moves into `impl Serialize for Field` in sc-error (feature `serde`), and sc-error-http turns on sc-error/serde: one writer, never u128/i128. Repeated keys in details are kept as sent, which is named in the release notes. Tests are not weakened, and the Int/UInt equality case and the number table are added. Known consumer use: sc-runtime tests/wire_regressions.rs:46. If Rand picks c, this contract does not apply.

D95 ruling (2026-12-28, Rand to run-lead): option a. sc-error 0.2.3 changes `ErrorDocument.details` and `.cause` to the ordered `sc_error::Field` type of the second amendment. This is a named exception to ADR-0001 section 2 ("0.2.x only adds"), because 0.2.2 is one day old and wrong for its users. GO to publish 0.2.3 once .116 lands green. The exception is written into ADR-0001 section 2 in .116's PR and named in the 0.2.3 CHANGELOG as a breaking change.

D96 (2026-12-28, runl on .119): REQ-CFG-0004 row 5 and REQ-CFG-0034 require the `Deserialize` details to list the paths of the files that contributed. They do not require byte-exact round-trip of non-UTF-8 paths. Details are JSON text, which cannot hold arbitrary bytes. Each path is written as `Path::to_string_lossy()`, as `Source::file` and `codes::paths` do today, and no byte-preserving representation is added. On Linux, the test asserts that each listed path equals `path.to_string_lossy()` of the original non-UTF-8 path. This matches the records exactly, so it is a correction of an over-assertion, not a weakening. No record change.

D97 (2026-12-28, run-phase-m.125): a pruning policy for the generated-build cache is moved out of phase m to the backlog. No record needs it, and .124 already bounds the cache: target/generated lives inside the worktree, so `cargo clean` or removing the worktree deletes it. The large caches in the disk incident were under /private/tmp, outside any worktree; reclaiming them is Rand's. Reopen only if a worktree's target/generated is measured growing without bound.

D98 (2026-12-28, run-fdr5): a per-crate isolated test step is moved to the backlog, linked to run-nmhv. CI's isolated build already caught the masked key-order failure; #577 merged red, which the rule that landing needs green CI already forbids. The cause, sc-config's global preserve_order, is owner decision run-nmhv.

D99 (2026-12-28, arch-comp review of sc-error #24): (1) sc-error records name the need, not a consumer. The Source of REQ-SEP-0005/0006 is "a Python wheel returns a library failure as an ScError value instead of raising it", and the ATM message id stays here in D67. (2) D67's sealed `IntoPyReturn` trait becomes one public function, `pub fn into_py_return<T, E>(result: Result<T, E>, py: Python<'_>) -> PyResult<Py<PyAny>>`. A sealed trait with a single impl adds a trait and a seal and gives nothing a function does not; the function is the smallest thing that meets the need. (3) The sc-error-py README states that the `testing` feature is enabled only for the wheel's own test build, never as a normal-dependency feature, because Cargo feature merging would put assert_sc_error into a released wheel.

D100 (2026-12-28, trinity on sc-error #24): the 0.2.4 release bumps the version literals in the sc-error-http/cli/py (and -ts if named) records the same way #21 did for 0.2.3, adding a D100 amendment line. sc-runtime's sc-error floor stays >=0.2.3, because 0.2.4 only adds.
