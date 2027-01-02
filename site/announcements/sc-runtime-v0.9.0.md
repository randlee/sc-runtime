# sc-runtime v0.9.0 — One Error Contract on Every Surface

**Released:** December 28, 2026 · **Tag:** `v0.9.0` · **Previous:** `v0.8.0` (December 26, 2026)

**Install:**
`cargo add sc-runtime@0.9.0` (the whole SDK publishes in lockstep at 0.9.0) ·
`pip install --upgrade sc-config-py` (Python ≥3.11, PyPI at 0.9.0) ·
`npm install @synaptic-canvas/runtime-ui@0.9.0` ·
`cargo generate --path template` from the tag, or the [GitHub release](https://github.com/randlee/sc-runtime/releases/tag/v0.9.0) artifacts

[README](https://github.com/randlee/sc-runtime/blob/develop/README.md) · [CHANGELOG](https://github.com/randlee/sc-runtime/blob/develop/CHANGELOG.md) · [Upgrade guide](https://github.com/randlee/sc-runtime/blob/develop/docs/upgrade/0.9.0.md) · [Release v0.9.0](https://github.com/randlee/sc-runtime/releases/tag/v0.9.0)

> 0.9.0 is a breaking release with one idea in it: every failure in the stack —
> library call, CLI exit, HTTP status, MCP tool error — is now one document with
> one vocabulary. The crates return `sc_error::Error` instead of a dozen
> crate-specific error enums, and the wire carries `sc-error/1` with a stable
> `code`, an uppercase `class`, an ordered `hints` array, a `details` object and a
> `cause` chain that survives adapters. The envelope still says `"version": "1"`
> and a success still has `error: null`; what changes is the shape of a failure.

---

## Rust Product Developer

**As a Rust product developer, I want one error type and one wire document across my CLI, HTTP and MCP surfaces, so that handling a failure is a decision I make once instead of a match arm per crate.**

The migration is mechanical at the call site and total in the graph. An operation, store, invoker or host callback now returns `Result<T, sc_error::Error>`; you define project failures with `sc_error::error_codes!` and call the generated constructors, attaching context with `with_field`, `with_hint` and `with_source`. Each crate exposes a borrowed typed view over that one error — `RuntimeError::of`, `CommandError::of`, `StorageError::of`, `CronError::of`, `ConfigError::of`, `TransportError::of`, `InvokeError::of`, `ScriptError::of`, `DesktopError::of` — where `of(&err)` returns `None` for a code owned by another catalog, so a propagated error keeps flowing through your layers without being rewritten into somebody else's enum. The views keep `Clone`, `PartialEq` and `Eq`, which keeps failure tests comparable.

Reading a failure is uniform too: `code().wire()` for the string that appears on the wire, `class()` for grouping, `message()` for display, `fields().hints` for recovery text. That is the same information a client of your tool sees. A failed operation looks like this on the CLI `--json` envelope, in an HTTP error body, and in `structuredContent` of an MCP tool result alike:

```json
{
  "version": "1",
  "ok": false,
  "data": null,
  "error": {
    "schema": "sc-error/1",
    "code": "INPUT.INVALID",
    "class": "INVALID_INPUT",
    "severity": "error",
    "message": "name is required",
    "details": {},
    "hints": [
      "Correct the input to match the operation's schema."
    ],
    "cause": []
  }
}
```

The uppercase `class` replaces the old `kind`; ordered `hints` replace the single nullable `suggested_action`, with hints added by `with_hint` first in call order and the declared hint last; `details` is always an object and `cause` always an array, which may hold nested error documents. The HTTP adapter maps classes to status — `INVALID_INPUT`/`ARGUMENT` 400, `NOT_FOUND` 404, `CONFLICT` 409, `UNAVAILABLE` 503, `INTERNAL` 500 — so handlers stop calling `ErrorKind::http_status_code()` themselves.

Behaviour that moved while the types moved: storage's old `Conflict` and `Unavailable` cases are `WriteConflict` and `StoreUnavailable`, and transactional retry is now `sc_storage::retry_conflict`, bounded to `MAX_CONFLICT_ATTEMPTS` (five total attempts, counter starting at zero) and retrying only write conflicts — never timeouts; caller-level retry of `StorageError::retryable()` errors is a separate policy you own. Cron gained a real not-found case: `ScheduleNotFound { id }` with `codes::schedule_not_found`, wire code `CRON.NOT_FOUND` unchanged but class now `NOT_FOUND`. Daemon startup, `RuntimeError::stores_failed` and the desktop crate-root `DesktopError` re-export are all covered in the [upgrade guide](https://github.com/randlee/sc-runtime/blob/develop/docs/upgrade/0.9.0.md), which lists the change per crate rather than asking you to diff the release.

The release is measured, not assumed: the hook benchmark records 8/8 cases inside their ceilings at `benchmark-v0.9.0` (Monty cold median 0.133 ms against a 0.5 ms ceiling, Python 3.11 cold 19.5 ms against 60 ms), and SQLite writes 156,725 row writes per second with 24,106 in the transactional path — write throughput up 0.32% over the prior campaign, transaction rate down 4.23% but still above its 24,000 floor.

## Plugin Author (module/transport consumer)

**As a plugin author, I want the shared error contract as a leaf dependency with no framework attached, so that adopting the vocabulary costs me one crate and no transitive surprises.**

The contract lives in `sc-error`, and every SDK crate requires `>=0.2.3` without an upper bound; the Rust HTTP, CLI and Python extension crates carry caret `0.2.3` requirements so their lockstep cohort resolves together. The point of the 0.2.3 floor is what it does *not* do to your build: the HTTP adapter keeps ordered fields and exact float parsing locally instead of turning on serde_json's `preserve_order`, `float_roundtrip` or `unbounded_depth` features for consumers, so `sc-error-http` cannot change how your own JSON is spelled or how deep it recurses. Depth limiting is an explicit preflight, not a global feature flag. If you depend on the transport or config layer alone, nothing about the runtime's process model comes with it, and the wire document you emit is the same one the rest of the fleet emits.

One sharp edge worth knowing before you migrate: a received document cannot restore a local Rust source chain. When you decode an error from another process, read its `cause` array directly rather than expecting `downcast_ref` to find your own types; and when you wrap a project failure inside a runtime failure, follow `source()` to reach the original code, message and hints — the wrapping error is deliberately generic. Python and TypeScript clients get the same document: `sc-config-py` returns a frozen `ScError` with `code`, `class_`, `message` and `hints` attributes plus `to_json()`, `@synaptic-canvas/runtime-ui` re-exports `ScError` as a type, `@synaptic-canvas/sc-error` ships `isScError` for validating untrusted documents, and the OpenAPI error component is now named `ScError`. *The SSOT for this repo predates those bindings, so the Python and TypeScript surface is reported here rather than under a persona of its own.*

## Template / CI Integrator

**As a team lead starting a new SC tool, I want the generated project's failures to be scriptable and its test artifacts to stay where I can prune them, so that CI reads exit codes instead of parsing prose and disk growth is bounded.**

Generated CLI failures now use `sc-error-cli` reporting with class-based exit codes, and in JSON mode the same shared error document appears in the envelope — so a pipeline can branch on a stable exit status and, when it needs detail, on `error.code` and `error.hints` without a screen-scraper. Anything you wrote against the old five fields (`kind`, `details: null`, `suggested_action`) needs the eight-field shape; the upgrade guide shows the before-and-after envelope for CLI, HTTP and MCP side by side.

Generated-project tests now default Cargo output to the worktree's `target/generated` instead of each temporary project, so an interrupted run leaves build artifacts in one prunable root; `SC_RUNTIME_GENERATED_TARGET_DIR` remains the override for CI that wants them elsewhere. Wizard generation commands own cleanup of their descendants, so a cancelled wizard does not leave orphaned processes behind. Adaptor test dependency declarations were corrected in the same pass, so a generated adaptor test resolves the storage dep it actually uses.

Everything advances together: the Rust SDK crates, the template, the Python binding and `@synaptic-canvas/runtime-ui` all move to 0.9.0, and the runtime tooling floor stays at **sc-compose 1.10.1**. Regenerate application types from the updated OpenAPI description — its error component is now `ScError` — and update HTTP, MCP, desktop and fake-client fixtures to carry all eight fields, or your type check will fail on documents that are correct.

## Observability Consumer

**Skipped for this release.** No new logging or telemetry surface lands in 0.9.0. The runtime still consumes `sc-observability-types` 1.5.0 for the shared error-code vocabulary — and that shared vocabulary is now the one on the wire, which is the closest this release comes to observability work — but the optional `sc-observability-otel` path remains an open commitment rather than a shipped feature, with the same "on means on, off carries no exporter" requirement as before.

---

## Version and availability

Every SDK crate publishes at 0.9.0 in lockstep — `sc-runtime`, `sc-command`, `sc-config`, `sc-storage`, `sc-transport`, `sc-script`, `sc-invoke`, `monty-invoke`, `sc-cron`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` and `sc-runtime-desktop`, with `sc-config-py` 0.9.0 on PyPI, `@synaptic-canvas/runtime-ui` 0.9.0 on npm, and build artifacts on the GitHub release. The sc-error cohort it requires is 0.2.3 or newer. Benchmarks recorded at `benchmark-v0.9.0` with rustc 1.100.1 and the pinned sc-compose 1.10.1 are in the [hook](https://github.com/randlee/sc-runtime/blob/develop/site/reports/benchmark/hook-benchmark-v0.9.0.html) and [SQLite](https://github.com/randlee/sc-runtime/blob/develop/site/reports/benchmark/sqlite-benchmark-v0.9.0.html) reports.

### Upgrading

Upgrade clients and the daemon together. During a rolling upgrade, accept both failure shapes and distinguish them by `error.schema` — a strict client that requires the old five fields will reject a 0.9 document. In Rust, move the SDK crates together, add a direct `sc-error = ">=0.2.3"` dependency wherever you name the error type, replace `OpError`/`ErrorKind` handlers with the views and `codes` constructors, and replace `RuntimeErrorKind` with `RuntimeError::of`. The [upgrade guide](https://github.com/randlee/sc-runtime/blob/develop/docs/upgrade/0.9.0.md) carries the per-crate call-site table and the fix for each break.

> Personas with no work in this release are named rather than omitted: the Observability Consumer gains no logging or telemetry change, and the Fleet operator / SRE still has no deployment surface here — daemon supervision and collector rollout remain sc-observability's and scterm's story. The release is carried by the Rust Product Developer and Template / CI Integrator sections, with the Plugin Author section covering the leaf contract and the client libraries that consume it.
