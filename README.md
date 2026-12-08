# sc-runtime

MIT-licensed SDK crates and a `cargo-generate` template for a JSON CLI, an HTTP daemon, SQLite, and optional MCP.

Website: <https://randlee.github.io/sc-runtime/>

## Crates

| Crate | Role |
| --- | --- |
| `sc-config` | JSON, YAML and TOML configuration with environment overrides |
| `sc-transport` | Local endpoint resolution and HTTP between a daemon and its CLI |
| `sc-command` | Response envelope and REST/MCP conversions |
| `sc-runtime` | Daemon assembly: instance lock, one router, graceful shutdown |
| `sc-record-attr` | No-op stand-in for `sc-lint-attributes`' `sc_lint` attribute, used by `sc-storage` until that release is on crates.io |
| `sc-storage` | Engine-neutral typed row storage contract (`Reader`, `Writer`, `Transactional`) |
| `sc-runtime-db-sqlite` | SQLite adapter for `sc-storage`: one serial writer plus a reader pool |
| `sc-runtime-db-sqlx` | PostgreSQL and MySQL adapters for `sc-storage` |
| `sc-invoke` | Async invocation contracts with process and Python invokers |
| `monty-invoke` | Monty script invoker for `sc-invoke` |
| `sc-cron` | Persistent cron scheduling over `sc-storage`, running jobs through `sc-invoke` |

The shared workspace package version is 0.5.0 and the workspace `rust-version` is 1.98.1. The publish order is `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-record-attr`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, then `sc-cron` ([release/sc-publish-consumer-input.json](release/sc-publish-consumer-input.json)). `sc-cron-commands` was removed in 0.5.0; see [CHANGELOG.md](CHANGELOG.md).

## Generate a project

The supported core path, from a checkout of this repository:

```bash
just new <dest> --var-file wizard/fixtures/sqlite-mcp.json
```

The driver checks the answers file against `wizard/answers.schema.json`, renders `template/` with `cargo generate`, renders the agent documents, then runs `just setup`, `just lint`, `just test`, `just build-cli`, and `just build-daemon` in the new project.

`wizard/fixtures/` holds the v0.1 combinations: `sqlite-mcp.json`, `sqlite-no-mcp.json`, and `sqlite-apache.json`.

On a development checkout the driver adds a `[patch.crates-io]` entry that points the generated project at `crates/` in this checkout. A release run keeps the crates.io version requirements and skips that patch. Pass `--release`, or set `SC_RUNTIME_RELEASE=1`. Template CI uses checkout mode on tags as well, since a tag can precede publication. The release owner runs the registry proof after publication as described in [the release guide](docs/development/sc-publish.md).

`cargo generate --path template` is the renderer the driver calls. Plain `cargo generate` is the same template with a values file and, on a development checkout, the driver's checkout patch.

## v0.1.0

Release notes: [docs/releases/v0.1.0.md](docs/releases/v0.1.0.md).

The v0.1.0 release included four crates, the template, and the Wyvern wizard (`wizard/wizard.json`, `wizard/pages/`, `scripts/run_wizard.py`). CLI auto-start, attribute-generated CLI tests, and a separate minimum Cargo version beyond Cargo from the 1.98.1 toolchain (including `cargo publish --workspace`) stay deferred.

[Benchmark results](site/reports/benchmark/index.html) cover SQLite throughput, hook latency and historical Monty rendering comparisons.
