# sc-runtime v0.4.0 — Sealed Surfaces, Typed Run Outcomes, and a Config Layer Python Can Use

**Released:** December 3, 2026 · **Tag:** `v0.4.0` · **Previous:** `v0.3.0` (November 23, 2026)

[Changelog](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md) · [Release notes](https://github.com/randlee/sc-runtime/releases/tag/v0.4.0) · [`sc-config` design](https://github.com/randlee/sc-runtime/tree/main/docs/sc-config)

```toml
sc-runtime  = "0.4.0"
sc-config   = "0.4.0"
sc-transport = "0.4.0"
sc-command  = "0.4.0"
sc-cron     = "0.4.0"
```

All published crates share one version. Update them together; pre-1.0, a minor bump may break the API.

---

## Rust Product Developer — a 0.4.0 that tells you exactly what broke

**As a Rust product developer, I want a batteries-included runtime for CLI, MCP, SQL/SQLite, daemon and web-server plug-ins, so that I don't re-implement tokio setup, storage, shutdown and retry in every SC tool.**

This is a sealing release. Shapes that used to be strings are typed: `RunOutcome::Failed(String)` becomes `Failed { code, message, recovery }`, `RunFailureParts::parse` is removed, and `failure_parts()` borrows the fields. `RuntimeError` is a struct — match `kind()` against `RuntimeErrorKind`, read fields through accessors, and construct application store failures with `RuntimeError::stores_failed`. Fixtures collapse to one constructor, `DaemonFixture::start_with(ready_builder, cleanup)`, which reports the first failed health probe and joins shutdown without returning a false `ServeFailed`. On the command side, `ErrorKind::all`, `OpError::suggested_action`, `ErrorKind::is_caller_error` and `OpError::with_remediation` are gone: identify caller errors by a 4xx `http_status_code()` and set the public `remediation` field. A server that exceeds the shutdown backstop now returns `RUNTIME.SERVE_FAILED`, and lock contention no longer carries an operating-system cause.

Everything that was never contract is now private, and stays private: `Endpoint::parse_os`, `ListenerIo`, `TransportCause::is_empty` and its `AsRef<str>`, `SqliteWriter`'s four tuning constants and `DBSQ.REPLY_TYPE_MISMATCH`, `HOOK_PROTOCOL`, `is_identifier`, `kill_budget`, and the `MAX_ENV_*` constants other than `MAX_ENV_VALUE_BYTES` (those now require `test-utils`, which belongs in test dependencies only). The `monty-test-handshake` feature is removed; coordinate Monty tests through registered `MontyHostRegistry` callbacks. `testing::instrument_router` is gone — exercise middleware through `DaemonFixture` or compose it on an ordinary Axum router. If you imported any of these, the compiler points at the consumer rather than a runtime surprise.

Configuration selection is now explicit instead of best-effort JSON. An explicit `.yaml`, `.yml` or `.toml` path selects its own format, a disabled format returns `CFG.UNSUPPORTED_FORMAT` even for an absent optional file, and non-regular paths (FIFOs, devices) return `CFG.READ` from both `Loader` and file sources rather than being read. Environment override paths are capped at 64 segments. Optional `yaml` and `toml` features add the formats to the synchronous layered loader; JSON needs neither. Because cargo feature unification can enable extra formats and make standard-layer probing ambiguous, keep one configuration file per stem. New accessors round out the error surface: `CronError::public_message()`, `TransportError::subject()` / `detail()` / `fact_text()`, `ConfigError::cause()`, plus `HookEnvironment::from_document`, `CronOperation::verb()` and a public `encode_payload` for external schedule stores.

---

## Plugin Author — leaf contracts that survive a bad day

**As a plugin author, I want stable, separately-published leaf contracts, so that I can depend on the transport or config layer without dragging the whole runtime into my crate.**

`sc-config` and `sc-transport` still carry no runtime dependency, and 0.4.0 makes the transport behave under pressure. A server listener now retries accept errors with backoff — file-descriptor exhaustion (`EMFILE`) no longer closes the listener and parks the server forever; the socket stays bound and accepts again when capacity returns. UDS socket paths that are symbolic links, including dangling ones, are rejected as `NotASocket` instead of being matched or removed. Non-timeout connection failures without a typed I/O cause are reported as `Request` rather than guessed as `DaemonNotRunning` from text, so trigger daemon-start advice only on `DAEMON.NOT_RUNNING`. `Client::with_header` returns `TRANSPORT.REQUEST` for an invalid header name instead of panicking.

Two wire details changed shape. Error `Display` uses the canonical `code()` even when an informational `code` field was modified — classify on `code()` and do not mutate that field. `Listener` remains usable with `axum::serve`; reach its stream and peer-address types through `axum::serve::Listener` when you need explicit bounds, and never parse their debug text.

---

## Observability Consumer — canonical events, value-free errors

**As a developer instrumenting an SC component, I want logging built into the runtime and an opt-in path to OpenTelemetry, so that I get consistent logs by default and OTLP export only when my deployment has a collector.**

`sc-command::observability::event` now constructs a canonical event carrying a shared diagnostic timestamp, so a CLI and its daemon emit the same record shape. `CronError::public_message()` produces value-free public error text, including typed store-persistence facts, for generated daemons to print. `TransportError::subject()` and `detail()` expose the shared error context without duplicating variant matching in every consumer, and `fact_text()` returns the `subject: detail` text used by `Display` and by the runtime's transport errors. Malformed-envelope and operation-error diagnostics keep the `ENVELOPE.DISCRIMINANT` code but may explain it differently: branch on codes, not on prose.

---

## Template / CI Integrator — generated projects move with the runtime

**As a team lead starting a new SC tool, I want a generated project skeleton that is already lint-clean and just-ready, so that "new repo" does not mean "new drift".**

The generated project carries the same breaks as the crates. `CronScheduleLimitsFields` and `schedule_limits_fields()` are removed — pass `CronConfig::row_limit()` to `ScheduleLimits::with_max_schedule_rows`. Daemon logging uses the application-owned `LoggingConfig` and returns `ObservabilityShutdown`; existing camelCase logging keys still work except `retainedLogPolicy`, which is now rejected outright (it was previously accepted and never applied), so remove it. CLI transport error details include the `http ` status prefix and omit the separator when the response preview is empty, and `UnsupportedEndpoint` names the endpoint as the subject. `schema::widget_record` is private; build records with `widget_record_from_columns`.

What the template gains: the generated CLI exposes `run(Command)`, the api-types crate exports `CRON_{START,END,LIST}_{VERB,PATH}` constants shared by CLI, REST and MCP dispatch without renaming operations, and the schema crate provides shared widget-row conversion, table validation and error-redaction helpers. Widget and row deletion now removes the selected row in SQLite, PostgreSQL and MySQL layouts; paired layouts delete the remote copy before SQLite, so a retry between the two deletes is safe. `read_rows` rejects serialized payloads above `MAX_ROW_PAYLOAD_BYTES` instead of returning them, malformed CLI configuration is reported on stderr, and the daemon relies on sc-runtime's request-ID middleware instead of installing a duplicate plus unused tracing instrumentation.

---

## Python Developer — the config layer, from Python

**As a Python developer, I want the same layered configuration model the Rust tools use, so that a script reads the fleet's config files and environment without re-implementing the loader.**

New in 0.4.0, the `sc-config` wheel provides `load_standard` and `load_files`. Configuration failures and per-value provenance come back as dictionaries — a success carries a list of provenance rows naming the layer that supplied each value — and the wheel enables YAML and TOML without PyYAML. The Rust crates remain the runtime's primary API; this is the config layer specifically, not a Python runtime.

---

## Skipped in this release

**Fleet operator / SRE** — 0.4.0 changes no deployment surface. Daemon supervision and collector rollout are still covered by the sc-observability and scterm releases.

---

## What's Next

`sc-storage` is held for 0.5.0 so the storage contract can settle without dragging the other five crates through another breaking minor. The sealing program continues: what is private stays private, and the public surface is the one the generated template and the fleet actually use.
