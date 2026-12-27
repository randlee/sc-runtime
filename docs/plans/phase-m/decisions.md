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
