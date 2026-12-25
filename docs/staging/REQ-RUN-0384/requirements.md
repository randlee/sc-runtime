# Requirement: Generated package names carry the project name

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0384: Generated package names carry the project name

**Status:** Active  

### Requirement Statement

Owner ruling run-phase-j.1.12 Part 6 (Rand, 19 Dec 2026): crates of a generated workspace must be publishable to crates.io without name collisions between projects. This record changes only the `[package] name`; each crate's `[lib] name`, directory name and binary names stay as they are, so no `use` path in generated Rust changes.

**MUST statements:**

- In a generated workspace, the `[package] name` in each `crates/<dir>/Cargo.toml` MUST equal the answers object's `project_name`, a hyphen, and `<dir>` (for example `widget-app-service`).

### Rationale

Rand, 19 Dec 2026: "it is 'publish=false' until the first consumer wants to publish, then they are blocked. We need to make this change sooner rather than later as I am starting sc-runtime projects ~1 per week today." Unprefixed names such as `service` or `cli` collide on crates.io across projects; the project name makes each package name unique to its project.

### Success Criteria

**Acceptance Criteria:**

- [ ] `tests/unit/generation/test_package_names.py`: for every fixture in `wizard/fixtures/*.json`, every `[package] name` in the rendered `crates/*/Cargo.toml` equals the fixture's `project_name`, a hyphen and the crate's directory name, and `cargo metadata` succeeds in the rendered workspace.
