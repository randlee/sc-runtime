# `sc-error-cli` Requirements

**ID Range:** REQ-SEC-0001 through REQ-SEC-0005
**Status:** Draft
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

---

Crate-level requirements for `sc-error-cli`. Extracted from the phase-m
anchors ANC-010 and ANC-011 (`docs/plans/phase-m/anchors.json`, locked by
Rand 2026-12-27). Entries follow the shared SC requirement template: each has
the sections **Requirement Statement**, **Rationale** and **Success
Criteria**, in that order. Every id is binding and is never reused.

## Purpose

`sc-error-cli` is the CLI extension for `sc-error`: it maps an
`sc_error::Error` to a process exit code and renders it to stderr. It lives in
`crates/sc-error-cli` as a self-contained folder with no path into
sc-runtime, so its ownership can move to the sc-error repository later.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-SEC-0001 through REQ-SEC-0005 | Requirements | - |

---

## REQ-SEC-0001: Self-contained crate published as `sc-error-cli` 0.2.4

**Status:** Active
**Version:** 1.4.0
**Last Updated:** 2026-12-27

### Requirement Statement

The crate lives in `crates/sc-error-cli` of the randlee/sc-error repository and depends on `sc-error` only.

**MUST statements:**

- The only normal dependency that the `crates/sc-error-cli/Cargo.toml` manifest declares MUST be `sc-error`.
- The crate MUST be published to crates.io under the name `sc-error-cli` at version `0.2.4`.
- The `crates/sc-error-cli/Cargo.toml` manifest MUST declare its `sc-error` dependency as `sc-error.workspace = true`, the randlee/sc-error workspace dependency at version `0.2.4`.

### Rationale

Owner words, ANC-010: "You can build a cli extension as well if it is a
cleaner design." Owner words, ANC-011: "Yes.  Use same version as sc-error
0.2.0". A crate with no path into sc-runtime can move to the sc-error
repository without change. Amended 2026-12-27 (phase-m, ANC-004): the owner chose a minimum `sc-error` version of 0.2.0 with no upper bound, as REQ-SEH-0001 states for sc-error-http.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-cli`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.3.0, decisions D64 and D65): the crate is a member of the randlee/sc-error Cargo workspace and declares `sc-error` through that workspace's `[workspace.dependencies]` entry, `{ path = "crates/sc-error", version = "0.2.1" }`, in lockstep with the workspace; this replaces the `>=0.2.0` requirement for this crate. sc-runtime crates keep their `>=0.2.0` floor on sc-error.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata` for `crates/sc-error-cli` lists `sc-error` as its only normal dependency.
- [ ] `cargo package -p sc-error-cli` produces `sc-error-cli-0.2.4.crate`.
- [ ] `cargo metadata --format-version 1 --no-deps` for `crates/sc-error-cli` reports the `sc-error` dependency with `req` equal to `=0.2.4`, resolved to the `crates/sc-error` path of the workspace.

### Related Documents

**External References:**

- [ANC-010](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEC-0002: Exit code from a caller-supplied class-to-exit-code table

**Status:** Active
**Version:** 1.1.0
**Last Updated:** 2026-12-27

### Requirement Statement

The crate maps an `sc_error::Error` to a process exit code by the error's
class. The table is data the caller supplies. The crate's default table maps
`ARGUMENT` and `USAGE` to 2; every other class gets 1.

**MUST statements:**

- The exit code for an `sc_error::Error` MUST be the exit code that the class-to-exit-code table gives for the error's class.
- The default class-to-exit-code table MUST map the classes `ARGUMENT` and `USAGE` to exit code 2.
- The exit code for an `sc_error::Error` whose class has no entry in the class-to-exit-code table MUST be 1.
- The crate MUST export the public function `exit_code_for_class(class: &str, table: &ExitTable) -> u8`, which returns the exit code for a class name, for the generated CLI of REQ-RUN-0709.

### Rationale

Owner words, ANC-010: "You can build a cli extension as well if it is a
cleaner design." The defaults keep today's generated CLI exit codes: 2 for
usage, 1 for failure. Success is exit code 0 and is not this crate's concern.
Amended 2026-12-27 (decision D92): `exit_code_for_class` stays public because the generated CLI of REQ-RUN-0709 maps a class name it holds without an `sc_error::Error`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test supplies a table mapping a test class to 3 and asserts an error of that class maps to 3.
- [ ] A test asserts the default table maps `ARGUMENT` and `USAGE` to 2.
- [ ] A test asserts errors of class `IO`, `INTERNAL` and a class absent from the table map to 1.
- [ ] A test calls `exit_code_for_class("USAGE", DEFAULT_EXIT)` and asserts 2, and with an absent class name asserts 1.

### Related Documents

**External References:**

- [ANC-010](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEC-0003: stderr rendering as text or as the sc-error/1 document

**Status:** Active
**Version:** 1.3.0
**Last Updated:** 2026-12-27

### Requirement Statement

The caller selects text or JSON rendering. This rendering applies only to an argument error or an error before an operation is chosen. A failure while running a chosen operation, including a transport failure such as `DAEMON.NOT_RUNNING`, is under `--json` an envelope on stdout (REQ-RUN-0202), not this stderr document.

**MUST statements:**

- In text rendering, the crate MUST write to stderr the error message on the first line, followed by each hint of the error on its own line.
- In JSON rendering, the crate MUST write to stderr the string `Error::to_json` returns for the error, on one line.
- The crate MUST export the public function `write_text_parts(out: &mut dyn Write, message: &str, hints: impl IntoIterator<Item = impl AsRef<str>>) -> io::Result<()>`, which writes the text rendering from a message and hints, for the generated CLI of REQ-RUN-0709.

### Rationale

Owner words, ANC-010: "You can build a cli extension as well if it is a
cleaner design." One stderr rendering shared by every CLI replaces a
per-CLI renderer. Amended 2026-12-27 (decision D29): the bare document on stderr is limited to errors outside an operation. Amended 2026-12-27 (decision D39): a transport failure while running a chosen operation is an operation failure, so the bare stderr document is limited to argument errors and errors before an operation is chosen. Amended 2026-12-27 (decision D92): `write_text_parts` stays public because the generated CLI of REQ-RUN-0709 renders a message and hints it holds without an `sc_error::Error`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test renders an error with two hints as text and asserts the output is three lines: the message, then the two hints in order.
- [ ] A test renders an error as JSON and asserts the output is one line equal to `Error::to_json` of that error.
- [ ] A test calls `write_text_parts` with a message and two hints and asserts the output is three lines: the message, then the two hints in order.

### Related Documents

**External References:**

- [ANC-010](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

## REQ-SEC-0004: `sc-error-cli` is a self-contained module outside the sc-runtime workspace

**Status:** Active
**Version:** 1.4.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Added 2026-12-27 (phase-m, architect decision D7; the module record [REQ-SEC-0001](requirements.md) states the crate name, version and dependencies). The sc-runtime workspace is the Cargo workspace that the repository root `Cargo.toml` declares. An sc-runtime crate is a member of that workspace.

**MUST statements:**

- The `crates/sc-error-cli` folder of the randlee/sc-error repository MUST hold the requirement records of `sc-error-cli` in its own `crates/sc-error-cli/docs/` folder.
- `sc-error-cli` 0.2.4 MUST be published to crates.io before every sc-runtime crate that depends on it is published.
- The pull-request CI of the randlee/sc-error repository MUST run the tests of `sc-error-cli` with `crates/sc-error-cli` as the working directory.
- The `crates/sc-error-cli/Cargo.toml` manifest MUST declare `version.workspace = true`, as a member of the randlee/sc-error repository's Cargo workspace.


### Rationale

Owner words, ANC-011: "Yes.  Use same version as sc-error 0.2.0". Architect decision D7: the extension modules are outside the sc-runtime workspace, so they are not in its shared-version release and can move to the sc-error repository with their records. crates.io rejects a crate whose dependency is not yet published, so this crate goes first. Amended 2026-12-27 (version 1.1.0, architect decision D33): the module is outside the sc-runtime workspace, so the workspace test run does not reach it; one pull-request workflow, `.github/workflows/sc-error-ext.yml`, runs each extension module's tests from its own folder, and this module's track owns its job in it.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-cli`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.3.0, decision D64): `sc-error-cli` is a member of the randlee/sc-error repository's Cargo workspace and takes the workspace version, the sc-error version; it declares `sc-error` through the randlee/sc-error workspace dependency, version 0.2.1, in lockstep with the workspace (decision D65). This supersedes the earlier rule that the module is not a member of a repository-root workspace.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata --no-deps` at the randlee/sc-error repository root lists `sc-error-cli` among `workspace_members`, with the same version as `sc-error`.
- [ ] `crates/sc-error-cli/docs/requirements.md` exists and holds every `REQ-SEC` record.
- [ ] The crates.io publish time of `sc-error-cli` 0.2.4 is earlier than that of every sc-runtime crate whose manifest depends on `sc-error-cli`.
- [ ] A randlee/sc-error workflow that runs on `pull_request` has a job step that runs `cargo test` with `working-directory: crates/sc-error-cli`, and that job passes on the pull request that adds it.

### Related Documents

**Requirements:**

- REQ-SEC-0001

**External References:**

- [ANC-010](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEC-0005: `report_exit` renders like `report` and returns `std::process::ExitCode`

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Source: architect decision D80 ([sc-runtime decisions](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)), from the atm-core review by fenix, requested by owner Rand. The crate adds `pub fn report_exit(error: &Error, json: bool, table: &ExitTable) -> std::process::ExitCode`, so a `main` can return the result directly.

**MUST statements:**

- `report_exit(error, json, table)` MUST write to stderr the same bytes that `report(error, json, table)` writes.
- `report_exit(error, json, table)` MUST return `ExitCode::from(exit_code(error, table))`.

### Rationale

Every CLI `main` converts the `u8` from `report` into `ExitCode`; one helper removes that repeated step while keeping one rendering (REQ-SEC-0003) and one exit table (REQ-SEC-0002).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test renders an error through the shared writer path for both text and JSON and asserts `report_exit` output equals `report` output.
- [ ] A test asserts `report_exit` returns `ExitCode::from(3)` for a table mapping the error's class to 3, and `ExitCode::from(1)` for an unmapped class.

### Related Documents

**External References:**

- [D80](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
