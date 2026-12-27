# Requirement: Layout of the workspace rendered from `template/`

**Status:** Active  
**Version:** 1.5.0
**Created:** 2026-09-19  
**Last Updated:** 2026-12-25
**Owner:** Rand Lee  

---

## REQ-RUN-0301: Layout of the workspace rendered from `template/`

**Status:** Active  

### Requirement Statement

The template is configured by `template/cargo-generate.toml`. Which crates render follows REQ-RUN-0326. Package names are `<project>-<role>` (REQ-RUN-0329). In the layout tree, each entry's comment states the condition under which the entry is rendered:

```text
<project>/
  Cargo.toml                  # workspace
  crates/
    api-types/                # always; rendered package <project>-api-types, library <project>_api_types
    schema/                   # when the layout has a store; package <project>-schema
    store-sqlite/             # when the layout includes SQLite
    store-postgres/           # when the layout's engine is Postgres
    store-mysql/              # when the layout's engine is MySQL
    store-adaptor/            # when the layout has two stores
    service/                  # always
    daemon/                   # always; src/main.rs, src/routes.rs, src/mcp.rs
    cli/                      # always
    desktop/                  # when `ui` is `web-desktop`
    pyext/                    # deferred, not in phase l: when `python_wheel` is true; package <project>-pyext
  ui/                         # when `ui` is not `none`
  api/
    openapi.json              # always; committed snapshot (REQ-RUN-0342)
    mcp-tools.json            # when `mcp` is true
  schema/<database>/          # when the layout has a store; one <engine>.tbls.json per engine (REQ-RUN-0343)
  config/
    default.json
  scripts/                    # always, rendered from template/scripts/; also pyproject.toml and the
                              # Monty and Python script endpoint examples when `script_endpoints` is true
  Justfile
  AGENTS.md
  CLAUDE.md
  .gitignore                  # lists config/local.json
  .github/workflows/ci.yml
```

A no-database layout renders no `schema` crate, no `store-*` crate, and no adaptor. A one-store layout renders that store and no adaptor. A two-store layout renders SQLite, that layout's one sqlx engine, and the adaptor. `crates/daemon/src/mcp.rs` is rendered exactly when the option `mcp` is `true`, as REQ-RUN-0359 states. `ui/`, `crates/desktop/` and the MCP App View files are rendered only as REQ-RUN-0334, REQ-RUN-0337 and REQ-RUN-0361 state (amended 2026-12-19, phase-j). The store directories a layout renders are REQ-RUN-0326; v0.1 rendered `crates/store-sqlite` only (amended 2026-10-25). Amended 2026-12-23 in phase-l (architect ruling R13): the layout gains the script endpoint files under `scripts/` when `script_endpoints` is true and `crates/pyext` when `python_wheel` is true (REQ-RUN-0385, REQ-RUN-0386). Deferred 2026-12-24 (not in phase l; architect ruling pyr, plan gate run-phase-l.48): `python_wheel`, `<project>-pyext` and maturin are deferred with REQ-RUN-0386 and sprint wh. The layout entry and the `pyext` checks below apply only when the option returns. The rendered `scripts/` directory already held the consumer check scripts rendered from `template/scripts/`; it is the generated project's own directory, distinct from the top-level `scripts/` directory of the `randlee/sc-runtime` repository.

Amended 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn): the api-types package is `<project>-api-types` and its library is `<project>_api_types` (REQ-RUN-0384, ADR-RUN-0305 point 12).

**MUST statements:**

- `template/` in the `randlee/sc-runtime` repository MUST be a `cargo-generate` template that renders a Cargo workspace.
- The rendered workspace MUST contain each entry of the layout tree whose condition the answers object meets.
- The rendered `.gitignore` MUST list `config/local.json`.

### Rationale

The crate boundaries exist for mechanical reasons, not style. `sqlx` requires one crate per database for its compile-time query checks. The CLI must not link the daemon's dependencies, which forces `cli` and `daemon` apart and puts the structs they share into `api-types`. `service` is separate so that REST and MCP have exactly one place to call. `config/local.json` is ignored because it holds the developer's local overrides.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each answers file in `wizard/fixtures/`, render the project with the driver (`just new <dest> --var-file <fixture>`) and assert the paths that layout includes exist, including `scripts/pyproject.toml` exactly when the fixture's `script_endpoints` is true and that the store and adaptor directories that layout excludes do not. `crates/daemon/src/mcp.rs` is present exactly when the fixture's `mcp` is `true`. Amended 2026-10-25.
- [ ] In each rendered project, `cargo metadata --format-version 1` shows the package names `<project>-<role>` for the crates that layout renders: `api-types`, `schema`, each store, the adaptor when the layout has two stores, `service`, `daemon`, `cli`, `desktop` when `ui` is `web-desktop`, and no others (`pyext` is deferred with `python_wheel`). Amended 2026-10-25, 2026-12-19 (ADR-RUN-0303 0.2.0) and 2026-12-23 (phase-l; the api-types package is `<project>-api-types`, as REQ-RUN-0384 and the shipped template name it).
- [ ] The rendered `.gitignore` contains the line `config/local.json`.
- [ ] The rendered project contains no file ending in `.j2` and no file copied from the top-level `wizard/` or `scripts/` directory of the `randlee/sc-runtime` repository. Every file in the rendered `scripts/` directory is rendered from `template/scripts/`. Amended 2026-12-23 (phase-l).

### Dependencies

**Related:**

- REQ-RUN-0354
- REQ-RUN-0355
- REQ-RUN-0356
- REQ-RUN-0357
- REQ-RUN-0358
- REQ-RUN-0359
- REQ-RUN-0361

### Implementation Notes

Open question: whether the template renders a service definition for the daemon (a launchd property list on macOS, and the Linux and Windows equivalents), and where in the rendered project it lives, is not decided; the question is owned by REQ-RUN-0206, which needs such a definition for the CLI's auto-start.

Open question: whether the template renders a `config/local.json` file, or only the `.gitignore` entry for one, is not stated. The keys of `config/default.json` are not stated either.

"v0.1" means the first release, in which the only database option was SQLite and the package names were the role names in the layout tree. Amended 2026-10-25. `AGENTS.md` and `CLAUDE.md` are produced from `template/AGENTS.md.j2` and `template/CLAUDE.md.j2` by `sc-compose`, not by `cargo-generate` (REQ-RUN-0305).

### Related Documents

These records do not yet import, so they are listed here rather than under Related: REQ-RUN-0206, REQ-RUN-0305, REQ-RUN-0326, REQ-RUN-0329 and REQ-RUN-0342 ([docs/requirements.md](../../requirements.md)); REQ-RUN-0334 ([file](../REQ-RUN-0334/requirements.md)); REQ-RUN-0337 ([file](../REQ-RUN-0337/requirements.md)); REQ-RUN-0343 ([file](../REQ-RUN-0343/requirements.md)). REQ-RUN-0354 to REQ-RUN-0358 were split from this record on 2026-12-19. REQ-RUN-0385 and REQ-RUN-0386 own the `script_endpoints` and `python_wheel` answers.
