# Changelog

All notable changes to the sc-runtime SDK crates are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the crates follow [Semantic Versioning](https://semver.org/) (pre-1.0:
a minor bump may break the API). All published SDK crates share one version.

Releases before 0.3.0 are described in `site/announcements/`.

## [0.10.0] - 2027-01-01

### Added

- Optional AI/chat generation option: the new `sc-ai` crate, selectable when
  generating an application, with a fixture adapter and an Ollama adapter.
  Without the option a generated app gains only a few shared types.
- `sc-invoke` named environment sources (`map`, `dotenv`, `config`) with
  per-job `env_source`, `env_passthrough` and `env` selection, and a
  long-lived session mode (`LaunchSpec`, `spawn_session`) for agent and CLI
  children. `sc-cron` jobs drop `CronApp::env` in favour of per-job
  environment selection.
- Session commands as `sc-command` operations over HTTP, CLI and MCP, with
  paged `events_after` replay and an SSE tail on HTTP.

### Changed

- **Breaking:** types used in `Envelope<T>` must derive
  `schemars::JsonSchema` as well as `utoipa::ToSchema`. See
  `docs/upgrade/phase-n.md` for the scheduled-job and invocation migration.
- Advance Rust SDK, Python binding, template and npm UI package versions to
  0.10.0 (`@synaptic-canvas/runtime-ui` 0.10.0).

### Release notes

- **Benchmarks skipped for this release.** No benchmark campaign was run for
  0.10.0: the host was busy with phase-o work, and the owner ruled the
  campaign may be skipped for this release only (bead run-40ra). The
  `benchmark-pass` publish-preflight check is removed for 0.10.0 and is
  restored right after publishing. Performance regressions found later are
  fixed at the end of phase-o.

## [0.9.0] - 2026-12-28

### Changed

- **Breaking:** SDK and generated-app failure paths adopt `sc_error::Error`
  and the `sc-error/1` wire document. Callers inspect stable wire codes or the
  typed catalog views instead of matching the former crate-specific error
  values; attached source errors, details and recovery hints survive adapters.
- Require `sc-error >=0.2.3` without an upper bound (D78), with caret `0.2.3`
  requirements for the Rust HTTP, CLI and Python extensions. The 0.2.3 HTTP
  adapter retains ordered fields and exact float parsing locally without
  enabling serde_json's `preserve_order`, `float_roundtrip` or
  `unbounded_depth` features for consumers.
- Generated CLI failures use `sc-error-cli` reporting and class-based exit
  codes, including the shared error document in JSON mode.
- Advance Rust SDK, Python binding, template and npm UI package versions to
  0.9.0 (`@synaptic-canvas/runtime-ui` 0.9.0).
- Generated-project tests default Cargo output to the worktree's
  `target/generated`; `SC_RUNTIME_GENERATED_TARGET_DIR` remains an override.
  Interrupted runs leave build artifacts in that prunable root rather than
  in each temporary project. Wizard generation commands own descendant cleanup.

## [0.8.0] - 2026-12-26

### Added

- `sc-script`: a consumer serves an endpoint, on the CLI, HTTP and MCP, whose
  body is a Monty or Python script, registered with one typed Rust line per
  endpoint. A Monty script calls host functions the app registers; a Python
  script receives a read-only or read-write database connection and the app's
  own objects. Script paths resolve
  from the configuration root, and a deployed app stages its script assets.
  Monty is the preferred kind. Python runs embedded in the daemon through the
  optional `python` feature (pyo3), on a thread pool the application sizes.
- Generated apps: embedded Python is opt-in, and generated CI exercises it.
- Benchmarks recorded at benchmark-v0.8.0: hook 8/8 cases within ceilings;
  SQLite write 161,751 and transaction 24,912 row writes per second.

### Changed

- Advance the Rust SDK, Python binding, template and npm UI package versions
  to 0.8.0 (`@synaptic-canvas/runtime-ui` 0.8.0).
- Pin the publish kit to sc-publish d9f9272 (sc-compose 1.10.1 floor).

## [0.7.2] - 2026-12-24

### Changed

- Generated libraries now use `<project>_<role>` (hyphens become underscores),
  including `<project>_api_types`; packages use `<project>-<role>`. To migrate an
  existing project, set each crate's `[lib] name` and update its own binary,
  integration-test, example and doctest imports. Keep dependency keys such as
  `schema` and `api_types` unchanged, with `package` pointing to the prefixed
  package. Rename the UI package to `<project>-ui`. Move an existing `widgets.db`
  to `<project>.db` and update configuration paths, or retain the existing path
  explicitly; the `widgets` table and schema are unchanged.

- Tests in the generated template and the sc-runtime crates are deterministic,
  using hexide-testing 0.2 (crates.io): no sleeps, real time or polling, with
  planted-hang negative controls (run-eztf, #521). Records NFR-CFG-0004 and
  NFR-RT-0003 now name hexide-testing 0.2.
- Advance the Rust SDK, Python binding, and template dependency versions to 0.7.2.

### Known gaps

- sc-invoke `ProcessInvoker::invoke` entry and monty VM-path deadline tests are
  partial (run-mpd7).

## [0.7.1] - 2026-12-23

### Fixed

- Publish the npm client as `@synaptic-canvas/runtime-ui` with public access.
  Generated UI imports, local checkout dependencies, and registry consumer checks
  use the scoped package. The source directory remains `packages/sc-runtime-ui`.
- Advance the Rust SDK, Python binding, and template dependency versions to 0.7.1.

## [0.7.0] - 2026-12-22

> Released to crates.io, PyPI and GitHub Releases. The `sc-runtime-ui` npm package was not published at 0.7.0; it publishes as `@synaptic-canvas/runtime-ui` from 0.7.1.

### Added

- **Presentations:** generated projects can select a Vue browser UI, a Tauri
  desktop shell, and an MCP App View. Shared screens call the same `AppClient`
  port through HTTP, Tauri, or MCP adapters in the new `sc-runtime-ui` npm package.
- **Desktop:** the new `sc-runtime-desktop` crate provides the Tauri operation
  bridge and attaches to an existing daemon or hosts it with the same singleton
  and shutdown rules.
- **Template CI:** a combined SQLite, desktop, browser, and MCP App fixture runs
  the consumer recipes and presentation smoke tests on hosted CI.
- **sc-command:** `OpError::suggested_action(&self) -> Option<&str>` is public
  again (it was made private in 0.5.0). Callers that format an error, such as
  the generated desktop app, read the recovery text from it instead of
  leaving it empty. The owner ratified it as a public item under
  ADR-RUN-0024 item 3 on 2026-12-21 (decision run-phase-j.243).

### Changed

- **Operations:** typed registration shares request schemas and response envelopes
  across HTTP and MCP; the CLI uses the same operation names and input errors.
- **Generation:** presentation dependencies and files are selected by `ui` and
  `mcp_app`; projects without a presentation keep those dependencies out.
- **Release:** all SDK crates move to `0.7.0`; `sc-runtime-desktop` publishes
  after the existing crates, and `sc-runtime-ui` uses the npm release channel.

## [0.6.0] - 2026-12-18

See the [v0.6.0 release announcement](site/announcements/sc-runtime-v0.6.0.md) for the scheduler's move to Jiff timestamps, atomic config writes, and upgrade steps.

## [0.5.1] - 2026-12-09

### Changed

- Generated Cargo package names use `<project-name>-<crate-directory>`. Existing projects may rename their packages and update dependency package names and `-p` selectors by hand before publishing.

- **Generation (#363, #364):** generated projects read the `sc-runtime` architecture contract only from their own tree and support the `cron` answer with a SQLite requirement.
- **Benchmark evidence:** SQLite campaigns now support eleven paired repetitions; benchmark recipes are exposed and report evidence follows the configured benchmark tag.
- **Release:** workspace version is the single source for crate and generated-project runtime dependency versions.

## [0.5.0] - 2026-12-08

### Breaking

- **sc-config:** `Loader` is no longer public. Use `load(app)` for the
  standard preset, or compose `Layers` with explicit `FileSource` and
  `EnvSource` values for a caller-selected directory and environment.

- **sc-cron:** Rebuilt as a thin scheduler over the `sc-storage` contract. The
  0.4 scheduler, hook protocol, worker and Monty host APIs are removed; the
  public API is `Cron<S>` (`new`, `with_log`, `with_clock`,
  `with_max_schedules`, `add`, `list`, `remove`, `set_enabled`, `trigger`,
  `run`) with `CronExpr`, `Schedule`, `NewSchedule`, `ScheduleId`, `CronError`,
  `CronApp`, `LogLevel`, `Clock` and `Timestamp`. Schedules are stored as rows
  of `sc_cron_schedules` (`id`, `name`, `body`) through any `sc-storage`
  adapter; jobs run through `sc-invoke` invokers. sc-cron depends on no
  database engine. Databases created by sc-cron 0.4.x are unsupported; no
  migration is provided.

- **sc-cron-commands:** The crate is removed. Scheduler integration moves to the
  rebuilt `sc-cron` in phase H.
- **sc-storage:** The legacy async/blocking storage trait families are removed.
  Replace `Storage`, `StorageQuery`, `AtomicStorage` and transaction-driver usage
  with `Reader<T>`, `Writer<T>`, `Tx` and `Transactional`; use the corresponding
  `sc_storage::sync` traits for synchronous callers. `StorageRow` remains the
  shared row description and codec contract.
- **sc-storage / sc-runtime-db-sqlite:** The `blocking` feature is renamed to
  `sync`. Update Cargo feature selections and replace blocking trait imports
  with the `sync` ports; the default feature remains `async`.

### Added

- **sc-invoke (new, first publish):** async invocation contracts (`Job`,
  `JobKind`, `Env`, `Output`, `Invoker`, `Invokers`, `InvokeError`,
  `ErrorKind`, `MAX_OUTPUT_BYTES`) with `ProcessInvoker` and `PythonInvoker`.
- **monty-invoke (new, first publish):** `MontyInvoker` runs Monty scripts as
  an `sc-invoke` invoker, with host functions through `HostCtx` and `HostFn`.
- **sc-cron:** published again at 0.5.0 (see Breaking).
- **sc-record-attr (new, first publish):** a no-op `sc_lint` attribute macro.
  `sc-storage` depends on it under the name `sc-lint-attributes`, so its record
  annotations compile from crates.io. It will be removed once a
  `sc-lint-attributes` release with `record(...)` is published.
- **sc-storage:** `Query`, `Filter`, `Op` and `Dir` for bounded typed queries;
  `Reader<T>`, `Writer<T>`, `Tx` and `Transactional`, with matching
  `sc_storage::sync` traits; a `conformance` module for adapter tests. `like`
  is ASCII case-insensitive in every adapter; keys, equality and ordering stay
  binary. A NULL key value is refused.
- **sc-runtime-db-sqlite:** `SqliteTx` with raw SQL through `SqlReader` and
  `SqlWriter`, the `sync` module, and the reader-lane metrics snapshots
  `ReaderLaneMetricsSnapshot` and `ReaderLanesMetricsSnapshot`.
- **sc-runtime-db-sqlx:** `PostgresStore`/`PostgresTx` (feature `postgres`,
  default) and `MySqlStore`/`MySqlTx` (feature `mysql`) implement the
  `sc-storage` contract. MySQL requires 8.0 or later (`utf8mb4_0900_as_ci`).
- **Release:** sc-invoke, monty-invoke and sc-cron join the publish order
  (9, 10, 11 after sc-config, sc-transport, sc-command, sc-runtime,
  sc-record-attr, sc-storage,
  sc-runtime-db-sqlite, sc-runtime-db-sqlx). Each published crate has a
  crates.io README and keywords/categories.

## [0.4.0] - 2026-12-03

### Breaking

- **sc-cron (`monty`):** CLI adapters now use the shared asynchronous child
  supervisor from the blocking feed. A descendant retaining output pipes after
  its leader exits now waits until the row deadline, replacing the former
  five-second post-leader pipe-drain bound; expiry records `TimedOut`.
  Cleanup emits `CHILD_REAP_TIMEOUT` / `CHILD_KILL_FAILED` in place of
  `COMPOSE_PIPE_DRAIN_TIMEOUT` / `COMPOSE_CHILD_KILL_TIMEOUT`.
  Pipe read failures remain `HOST_OUTPUT`, and interrupted reads still retry.

- **sc-cron:** `RunOutcome::Failed(String)` becomes
  `Failed { code: Option<&'static str>, message: String, recovery: Option<&'static str> }`.
  Construct and match these fields directly. `RunFailureParts::parse` is removed;
  `failure_parts()` borrows the typed fields and omits a phase prefix.
  Display, stored outcome text and terminal event detail bytes keep their existing format.
  A leading `stop check: ` precedes the code only for `HOST_REPLY` and `HOOK_FAILED`;
  every other code precedes the complete message.
  Unknown historical codes decode as opaque messages; custom codes and recovery hints
  outside the static inventory preserve text but may lose typed identity on a store read.

- **sc-command:** removed `ErrorKind::all` and made `OpError::suggested_action`
  private. List the kinds your caller handles; read the serialized
  `suggested_action` field when you need its wire projection. The five wire
  kinds, status mapping and suggestion string/null representation are unchanged.
- **sc-transport:** `Endpoint::parse_os` is private to the crate. Pass `OsStr`
  flag/environment inputs to `resolve_endpoint`, or parse Unicode endpoint
  text through `FromStr`.

- **sc-runtime-db-sqlite:** the four tuning constants (`CHANNEL_CAPACITY`,
  `BATCH_TIME_BUDGET`, `WRITE_DEADLINE`, `SHUTDOWN_JOIN`) are private. Remove
  their imports; `SqliteWriter::open`, `execute` and `transaction` retain their
  fixed policy and signatures. `SqliteWriterError::ReplyTypeMismatch` and its
  `DBSQ.REPLY_TYPE_MISMATCH` code are removed: typed reply closures prevent
  that state. Remove matches or constructors for that variant; actual writer
  exits, including body panics, still return `ChannelClosed`.
- **sc-cron:** `HookOutput::stop_decision` and `HookOutput::run_outcome` are
  private implementation details. Use `PythonHook` through the scheduler or
  interpret the public `HookOutput` fields in a direct caller.
- **sc-cron (`test-utils`):** `WorkerHandle::shutdown_probe`,
  `Scheduler::subscribe_monty_feeds`, and
  `Scheduler::wait_monty_shutdown_deadlines` are removed from the public API.
  Exercise shutdown through the worker and application-owned signals.
- **sc-cron (`test-utils`):** hidden `process::testing` helpers and
  `SystemJitter::jitter_without_entropy` are removed; fault tests now use private
  unit-test access. Use the public process supervisor and `JitterSource::jitter`
  for application behavior.
- **sc-cron (`monty`):** the `monty-test-handshake` feature is removed. Enable
  `monty` and coordinate tests through registered `MontyHostRegistry` callbacks.
- **sc-runtime:** MCP JSON body read errors now return HTTP 400 when the
  configured size limit was not exceeded; oversized bodies still return 413.
  Handle other body read failures separately from oversized requests.
- **sc-transport (`server`):** UDS socket paths that are symbolic links are
  rejected as `NotASocket`, including dangling links. Replace a link with a
  socket path rather than matching the previous bind failure or allowing the
  link to be removed.
- **sc-cron (0.4.0):** `HOOK_PROTOCOL`, `is_identifier`, and `kill_budget`
  are private implementation details. Remove direct imports and use the public
  hook APIs, `ScheduleName::new`, and `RunTimeout::new`. The `MAX_ENV_*`
  constants other than `MAX_ENV_VALUE_BYTES`, plus
  `Scheduler::subscribe_monty_feeds` and
  `Scheduler::wait_monty_shutdown_deadlines`, now require `test-utils`.
  Enable that feature only in test dependencies. `RunFailureParts` and
  `RunOutcome::failure_parts` remain public for consumers.
- **sc-transport (`server`):** `ListenerIo` is removed, and the listener's
  stream and peer-address representations have changed. `Listener` remains
  usable with `axum::serve`; use its associated types through
  `axum::serve::Listener` when explicit bounds are needed, and do not parse
  their debug text.
- **sc-transport:** `TransportCause::is_empty` and `AsRef<str>` are removed.
  Use `cause.as_str()` and `cause.as_str().is_empty()` instead. Error display
  now uses the canonical `code()`, even when an informational `code` field was
  modified; use `code()` for classification rather than mutating that field.
- **sc-transport:** non-timeout connection failures without a typed I/O cause
  are now `Request`, rather than being guessed as `DaemonNotRunning` from text.
  Handle `Request` separately; trigger daemon-start advice only for
  `DAEMON.NOT_RUNNING`.
- **sc-runtime:** `RuntimeError` is now a struct. Replace variant matching with
  `kind()` and `RuntimeErrorKind`, read fields through the accessors, and
  construct application store failures with `RuntimeError::stores_failed`.
- **sc-runtime (`test-util`):** `testing::instrument_router` is removed.
  Exercise runtime middleware through `DaemonFixture`, or compose middleware
  on an ordinary Axum router in the test.
- **sc-runtime (`test-util`):** fixture `start`, `start_with_cleanup`,
  `start_with_logger`, and `start_with_mcp` are replaced by
  `DaemonFixture::start_with(ready_builder, cleanup)`. Configure stores, routes,
  logger, and optional MCP on `Daemon::builder`; pass `|| async {}` when no
  cleanup is needed. Startup reports the first failed health probe, and
  `shutdown()` joins without returning a false `ServeFailed` for a slow join.
  Await shutdown completion and handle actual runtime errors or thread panics.
- **sc-runtime:** a server that exceeds the shutdown backstop now returns
  `RUNTIME.SERVE_FAILED`. Lock contention no longer carries an operating-system
  cause, and transport error causes no longer use the former field labels.
  Handle the shutdown result explicitly and use error codes and accessors
  instead of matching the old cause text.
- **sc-command:** `ErrorKind::is_caller_error` and `OpError::with_remediation`
  are removed. Identify caller errors by a 4xx `http_status_code()` and set the public
  `remediation` field when attaching structured remediation.
- **sc-config:** explicit `.yaml`, `.yml`, and `.toml` paths now select their
  format instead of being parsed as JSON. A disabled format returns
  `CFG.UNSUPPORTED_FORMAT`, even for an absent optional file. Enable the format
  feature or rename JSON inputs; check matches for the new `UnsupportedFormat`
  and `AmbiguousFile` variants. Cargo feature unification can enable additional
  formats and make standard-layer file probing ambiguous; keep one file per stem.
- **sc-config:** non-regular file paths (FIFOs, devices) return `CFG.READ`
  from both `Loader` and file sources; `Loader` no longer reads them. Environment
  override paths are limited to 64 segments. Replace non-regular inputs and
  shorten longer paths. `Parse` and `Override` display text has changed; use
  stable error codes rather than matching message text.
- **sc-config:** `StandardContext::with_home_var` is removed. Use the derived
  `<FAMILY>_HOME` variable (for example `SC_AGENT_HOME`) or `with_home(dir)`.
- **sc-cron-commands:** `cron.end` validates generation, then name, then reason.
  When both name and reason are invalid, `details.reason` is now
  `invalid_specification` instead of `end_reason`; `CRON.INVALID_INPUT` is
  unchanged. Update validation-error matches to follow this precedence.
- **sc-runtime-db-sqlite:** `SqlValue` now re-exports
  `rusqlite::types::Value`: type identity changes, the enum is exhaustive,
  and it implements `ToSql`. Use that native type and align direct rusqlite
  dependencies with 0.43, which is now part of this crate's public API.
- **sc-runtime-db-sqlite:** `WriterConn` gains a lifetime, and `transaction`
  requires a closure valid for every borrowed connection lifetime. Update
  explicit annotations to `WriterConn<'_>` and avoid retaining the borrowed
  connection outside the transaction closure; inferred closures still work.

### Added

- **sc-command:** `observability::event` constructs a canonical event with a shared diagnostic timestamp.
- **sc-cron-commands:** `CronOperation::verb()` returns the canonical wire command for an operation.
- **sc-cron:** `HookEnvironment::from_document(text)` builds a policy from dotenv text using the existing parser and file limits.
- **sc-cron:** `CronError::public_message()` provides value-free public error
  text, including typed store persistence facts. Generated daemons use it.
  `encode_payload` is now public for external schedule-store implementations.
  `EndSchedule::new` validates the reason when constructing an end operation.
- **sc-transport:** `TransportError::subject()` and `detail()` expose shared
  error context without duplicating variant matching in consumers.
  `TransportError::fact_text()` returns the `subject: detail` text used by
  `Display` and by sc-runtime's transport errors.
- **sc-config:** `ConfigError::cause()` returns cause text without the stable
  error code or recovery advice.
- **sc-config:** optional `yaml` and `toml` features add YAML and TOML
  configuration files to the existing synchronous layered loader. JSON remains
  available without either feature.
- **sc-config for Python:** the `sc-config-py` wheel provides `load_standard`
  and `load_files`, with configuration failures and per-value provenance
  returned in dictionaries: success has a list of provenance rows. The wheel
  enables YAML and TOML without PyYAML.

### Changed

- **sc-transport (`server`):** accept errors now use axum's retry handling.
  Errors such as file-descriptor exhaustion (`EMFILE`) are retried with backoff
  instead of closing the listener and parking the server forever. The listener
  stays bound and can accept again when capacity returns.
- **sc-runtime:** instance-root setup failures for existing files now report
  the operating system's error text; the `InstanceFailed` kind and code remain unchanged.
- **Workspace:** the shared crate version moves to 0.4.0. Update related
  `sc-*` dependencies together to avoid mixing incompatible shared types.
- **sc-cron:** a cancelled schedule listing may emit one final `row.corrupt`
  warning for a corrupt row already being decoded.
- **sc-runtime-db-sqlite:** `SqliteWriter::open` opens and configures the
  connection before starting the writer thread; a hung open can block indefinitely.
- **sc-command:** malformed envelope and operation-error diagnostics retain the
  `ENVELOPE.DISCRIMINANT` code but may use different explanatory wording.

### Fixed

- **sc-transport:** `Client::with_header` returns `TRANSPORT.REQUEST` for an
  invalid header name instead of panicking. (#255)
- **sc-cron:** hook environment resolution enforces its entry limit at each
  intermediate insertion, even when later operations would reduce the count. (#256)
- **sc-config:** environment provenance follows override order when a later
  alias replaces an ancestor of an earlier value. (#257)
- **sc-config:** the configured home variable is excluded from environment
  aliases as well as prefix-based overrides. (#258)

### Template (generated projects, not a published crate)

#### Breaking

- `CronScheduleLimitsFields` and `schedule_limits_fields()` are removed.
  Pass `CronConfig::row_limit()` to `ScheduleLimits::with_max_schedule_rows`.
- Daemon logging configuration now uses the application-owned `LoggingConfig`,
  and logger shutdown returns `ObservabilityShutdown`. Update direct uses of
  `sc_observability::LogSettings` and shutdown error types; existing camelCase
  logging configuration keys remain valid except `retainedLogPolicy`, which is
  now rejected (it was accepted but never applied). Remove it from config.
- CLI transport error details now include the `http ` status prefix and omit
  the separator for an empty response preview. For `UnsupportedEndpoint`, the
  endpoint is now the subject instead of an empty subject plus full display
  text. Update consumers that match these diagnostic fields or text.
- `schema::widget_record` is private. Build records with
  `schema::widget_record_from_columns`.

#### Added

- The generated CLI exposes `run(Command)`; the schema crate provides shared
  widget-row conversion, table validation, and error-redaction helpers.
- The api-types crate exports `CRON_{START,END,LIST}_{VERB,PATH}` constants,
  shared by CLI, REST, and MCP dispatch without changing operation names.

#### Fixed

- Widget and row deletion now removes the selected row in SQLite, PostgreSQL,
  and MySQL layouts. Paired layouts delete the remote copy before SQLite;
  retries are safe if a failure occurs between the two deletes.

#### Changed

- SQLite `read_rows` rejects serialized row payloads above
  `MAX_ROW_PAYLOAD_BYTES` instead of returning oversized payloads.
- Malformed CLI configuration is reported on stderr. The daemon relies on
  sc-runtime's request-ID middleware and no longer installs duplicate
  request-ID middleware or unused tracing instrumentation.
- MCP service constructors share one internal builder; `service`,
  `service_with_cron_executor`, and the `CronServices::with_*` setters remain
  available.

## [0.3.0] - 2026-11-23

### Breaking

- **sc-config:** `ConfigError` is now `#[non_exhaustive]` and has two new
  variants, `UnknownKey { path, key }` (code `CFG.UNKNOWN_KEY`) and
  `SourceFailed { origin, message }` (code `CFG.SOURCE`). (#157)
  *Migration:* add a wildcard arm (`_ => ...`) to every exhaustive `match`
  on `ConfigError`. You can also branch on `ConfigError::code()`, which is
  stable.
- **sc-config:** `ConfigError::MissingDefault` now means "a required
  configuration file is absent", for any required file, not only
  `default.json`. Its `Display` text changed from `default configuration file
  not found at <path>` to `required configuration file not found: <path>`,
  and its recovery text changed too. The code `CFG.MISSING_DEFAULT` did not
  change. (#157)
  *Migration:* match on the variant or on `code()`, not on the message text.
- **All crates:** the shared version is now 0.3.0. Update every `sc-*`
  requirement together (for example `sc-config = "0.3.0"`). A consumer that
  mixes 0.2.x and 0.3.x `sc-*` crates gets two copies of the shared types.
- **All crates (MSRV):** the workspace now uses one Rust toolchain,
  1.98.1. `rust-version` went from 1.94.1 to 1.98.1, and the release
  toolchain in `release/` matches. (#158)
  *Migration:* build with rustc >= 1.98.1 (`rustup toolchain install
  1.98.1`), and raise `rust-version` in your own manifests if you declare
  one.
- **sc-cron (`monty` feature):** `monty` and `monty-types` went from 1.4 to
  1.6. The 1.6 crates are the reason for the rustc 1.98 requirement. (#158)
  *Migration:* if you depend on `monty` directly next to `sc-cron`'s
  `monty` feature, move to 1.6 too so only one copy resolves.
- **sc-cron, sc-runtime-db-sqlite (SQLite):** `rusqlite` went from 0.39 to
  0.43, which resolves `libsqlite3-sys` 0.40. (#158)
  *Migration:* a consumer that also uses `sqlx` with SQLite needs
  `sqlx >= 0.9.1`, the first release that accepts `libsqlite3-sys` 0.40
  (`>=0.30.1, <0.41.0`). Any direct `rusqlite` dependency must move to 0.43,
  because the native `links = "sqlite3"` library can only resolve once.

### Added

- **sc-config:** a layered configuration engine that callers can extend.
  `Layers` stacks sources that implement the public (unsealed) `LayerSource`
  trait. A layer pushed later takes precedence over earlier ones. `Layers`
  resolves them into `Resolved` and then into the caller's type. (#157;
  design in #154, ADR-CFG-0004/0005, REQ-CFG-0005..0010)
- **sc-config:** built-in sources:
  - `FileSource`, for JSON files: required or optional. An `accepts` list
    rejects keys outside it with `ConfigError::UnknownKey`.
  - `EnvSource`, for environment variables: a literal prefix plus aliases.
  - `ValueSource`, for values supplied in code.
  (#157)
- **sc-config:** per-leaf provenance. `Resolved::rows()` returns
  `ResolvedRow` entries that record, for each key, which layer supplied its
  value. Each `Source` carries an open `SourceKind`. (#157)
- **sc-config:** `StandardLayers`, `StandardContext` and `Slot` give a fixed
  standard order of 7 slots: `Defaults`, `System`, `User`, `Project`,
  `Local`, `Env`, `Flags`. `insert(Slot, source)` adds a source to a slot.
  The user folder is found in this order: `with_home(dir)`; then the
  `<FAMILY>_HOME` variable (for example `SC_AGENT_HOME` for family
  `sc-agent`), which `with_home_var` can rename; then `<home>/.<family>/`.
  (#157)
- **sc-runtime:** `testing::instrument_router` is back behind the
  `test-util` feature, with its former five-argument signature. Published
  0.2.0 had removed it. It applies the current timeout and
  request-tracking/logging middleware, so tests can choose a short HTTP
  deadline. (#131)

### Changed

- **sc-config:** `Loader` is now a preset stack on the new `Layers` engine,
  so there is a single loading pipeline. Its observable behaviour is the
  same: the existing tests pass unedited. Dependencies are still only
  `serde` and `serde_json`. Loading is still synchronous. (#157)
- **template:** generated projects pin `sc-*` crates at 0.3.0. (this
  release)
- **template:** generated projects declare `rust-version = "1.98.1"`, and
  generated CI uses 1.98.1. The daemon template's `main.rs` adds
  `#![recursion_limit = "256"]`, which rustc 1.98 needs to lay out the
  daemon future when the MySQL store is generated. (#158)
  *Migration (existing generated projects):* add
  `#![recursion_limit = "256"]` to the daemon crate root if
  rustc 1.98 reports a query-depth overflow.
- **sc-command, sc-runtime, template daemon:** `rmcp` went from 3.8 to 3.9.
  (#158)
- **Compatibility rule:** anchor ANC-006 was amended to v4 with owner
  approval. `rusqlite` now tracks the newest release whose `libsqlite3-sys`
  the consuming repository's `sqlx` accepts. (#158)
- **template:** the generated consumer upgrades to sc-lint 0.8.6, with a
  synchronized bootstrap. The generated SQLite concurrency regression now
  uses two independent stores. (#129)

### Fixed

- **sc-runtime:** downstream tests that relied on
  `testing::instrument_router` compile again (see Added). (#131)

### Security

- RUSTSEC-2026-0459: `rusqlite` 0.39 -> 0.43 and `libsqlite3-sys`
  0.37 -> 0.40 (see the SQLite migration note under Breaking). (#158)
- RUSTSEC-2026-0462: `rmcp` 3.8 -> 3.9.0, in the workspace, the template
  daemon and the contract/consumer fixtures. (#158)
- RUSTSEC-2026-0592: `url` 2.5.8 -> 2.5.9, in all lockfiles. (#158)
- RUSTSEC-2026-0543 (chrono is unmaintained; this is not a vulnerability)
  is ignored in `deny.toml`. No chrono-free release exists: `cron` 0.17,
  `rmcp` 3.9 (through `schemars` 1.2.3) and `sc-cron` itself use chrono.
  Replacing chrono is tracked in #159. (#158)
- `deny.toml`: removed the stale ignores RUSTSEC-2024-0436 (paste) and
  RUSTSEC-2023-0089 (atomic-polyfill, monty 1.4). No crate in the resolved
  graph matches them anymore. (this release)

### Internal (not user-visible)

- Repository tooling, agent and QA-process updates: #134, #137, #138, #139,
  #141, #142, #143, #145, #146, #147, #150, #155, #156. CI fixes for template
  generation (merge 2052e9e).
- Documentation and planning only: Phase C closeout (#126), v0.2.0
  announcement (#125, #127), honest-work guidance (#130), PRD v2.1 (#148),
  Slotted Nanoservice PRD draft (#144, #149), sc-config layered design
  (#154).

[0.4.0]: https://github.com/randlee/sc-runtime/compare/v0.3.0...develop
[0.3.0]: https://github.com/randlee/sc-runtime/compare/v0.2.0...v0.3.0
