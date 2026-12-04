# sc-runtime

Seven MIT-licensed library crates and a `cargo-generate` template for a JSON CLI, an HTTP daemon, SQLite, and optional MCP.

## Crates

| Crate | Role |
| --- | --- |
| `sc-storage` | Engine-neutral typed row storage contracts |
| `sc-config` | JSON, YAML and TOML configuration with environment overrides |
| `sc-transport` | Local endpoint resolution and HTTP between a daemon and its CLI |
| `sc-command` | Response envelope and REST/MCP conversions |
| `sc-runtime` | Daemon assembly: instance lock, one router, graceful shutdown |
| `sc-cron` | Persistent scheduling and job execution |
| `sc-cron-commands` | Scheduler command integration |

The workspace crate version is 0.4.0. Publish order is `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron`, then `sc-cron-commands`. `sc-storage` is held back from the 0.4.0 release (`publish = false`) and is planned for 0.5.0; no published 0.4.0 crate depends on it. The workspace `rust-version` is 1.98.1.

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
