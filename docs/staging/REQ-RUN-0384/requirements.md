# Requirement: Generated package names carry the project name

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-25  
**Owner:** Rand Lee  

---

## REQ-RUN-0384: Generated package names carry the project name

**Status:** Active  

### Requirement Statement

Owner ruling run-phase-j.1.12 Part 6 (Rand, 19 Dec 2026): crates of a generated workspace must be publishable to crates.io without name collisions between projects. Amended 2026-12-25 (issue #533, owner-backed ruling pyr, run-phase-l.waves-wave_1.rn): each crate's `[lib] name` carries the project name too, and the workspace dependency keys stay the directory name, so `use schema::` keeps working inside the workspace; directory names and binary names stay as they are.

**MUST statements:**

- In a generated workspace, the `[package] name` in each `crates/<dir>/Cargo.toml` MUST equal the answers object's `project_name`, a hyphen, and `<dir>` (for example `widget-app-service`).
- In a generated workspace, the `[lib] name` in each `crates/<dir>/Cargo.toml` MUST equal the answers object's `project_name`, an underscore, and `<dir>`, with every hyphen turned into an underscore (for example `widget_app_service`).
- In a generated workspace, the root `[workspace.dependencies]` key for each generated crate MUST equal its `<dir>`.

### Rationale

Rand, 19 Dec 2026: "it is 'publish=false' until the first consumer wants to publish, then they are blocked. We need to make this change sooner rather than later as I am starting sc-runtime projects ~1 per week today." Unprefixed names such as `service` or `cli` collide on crates.io across projects; the project name makes each package name unique to its project. The crate's own binaries, tests, examples and doctests import the real `[lib]` name, while other workspace crates import the role through the dependency key (owner-backed ruling pyr, issue #533).

### Success Criteria

**Acceptance Criteria:**

- [ ] `tests/unit/generation/test_package_names.py`: for every fixture in `wizard/fixtures/*.json`, every `[package] name` in the rendered `crates/*/Cargo.toml` equals the fixture's `project_name`, a hyphen and the crate's directory name, and `cargo metadata` succeeds in the rendered workspace.
- [ ] The same test asserts that every rendered `[lib] name` equals the fixture's `project_name` with hyphens turned into underscores, an underscore and the directory name with hyphens turned into underscores, and that each root `[workspace.dependencies]` key for a generated crate is its directory name.
