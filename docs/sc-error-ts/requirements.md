# `sc-error-ts` Requirements

**ID Range:** REQ-SET-0001 through REQ-SET-0004
**Status:** Draft
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

---

Package-level requirements for `sc-error-ts`. Extracted from the phase-m
anchors ANC-008 and ANC-011 (`docs/plans/phase-m/anchors.json`, locked by
Rand 2026-12-27) and sc-error 0.2.0's JSON schema `schema/error-1.json`.
Entries follow the shared SC requirement template: each has the sections
**Requirement Statement**, **Rationale** and **Success Criteria**, in that
order. Every id is binding and is never reused.

## Purpose

`sc-error-ts` is the TypeScript support for `sc-error`: it gives TypeScript
callers a type and a type guard for the sc-error/1 document. It lives in
`packages/sc-error-ts` as a self-contained folder with no path into
sc-runtime, so its ownership can move to the sc-error repository later.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-SET-0001 through REQ-SET-0004 | Requirements | - |

---

## REQ-SET-0001: Self-contained npm package published as `@synaptic-canvas/sc-error` 0.2.2

**Status:** Active
**Version:** 1.2.0

### Requirement Statement

The package lives in `packages/sc-error-ts` of the randlee/sc-error repository and depends on nothing in
sc-runtime.

**MUST statements:**

- The package in `packages/sc-error-ts` MUST be published to the npm registry under the name `@synaptic-canvas/sc-error` at version `0.2.2`.

**MUST NOT statements:**

- The `packages/sc-error-ts/package.json` manifest MUST NOT declare a dependency on any sc-runtime package.

### Rationale

Owner words, ANC-008: "We can build Python and typescripts on the new repo, I
would recommend prototyping these as separate modules/tools as part of your
plan and we will move to sc-error repo." Owner words, ANC-011: "Yes.  Use
same version as sc-error 0.2.0". A package with no path into sc-runtime can
move to the sc-error repository without change.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`packages/sc-error-ts`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

### Success Criteria

**Acceptance Criteria:**

- [ ] `packages/sc-error-ts/package.json` has `name` `@synaptic-canvas/sc-error` and `version` `0.2.2`, and `npm pack` produces `synaptic-canvas-sc-error-0.2.2.tgz`.
- [ ] No entry of `dependencies`, `devDependencies` or `peerDependencies` in `packages/sc-error-ts/package.json` names an sc-runtime package or a path outside `packages/sc-error-ts`.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SET-0002: `ScError` type and type guard from `schema/error-1.json`

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- The package MUST export a TypeScript type `ScError` generated from sc-error's `schema/error-1.json`.
- The package MUST export a type guard for `ScError` that returns `true` for a value exactly when that value is valid against `schema/error-1.json`.

### Rationale

Owner words, ANC-008: "We can build Python and typescripts on the new repo, I
would recommend prototyping these as separate modules/tools as part of your
plan and we will move to sc-error repo." Generating the type from sc-error's
schema keeps one definition of the sc-error/1 document.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test imports `ScError` and the type guard from the package.
- [ ] A test runs the type guard over documents valid and invalid against `schema/error-1.json` and asserts it returns `true` for exactly the valid ones.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SET-0003: Build check for a stale generated `ScError` type

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- The package's build check MUST fail when the `ScError` type in the package differs from the type generated from `schema/error-1.json`.

### Rationale

A type that drifts from the schema would accept or reject documents
differently from sc-error; failing the build makes the drift visible.

### Success Criteria

**Acceptance Criteria:**

- [ ] With the `ScError` type edited by hand, the build check exits non-zero; with the type freshly generated, it exits 0.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

## REQ-SET-0004: `@synaptic-canvas/sc-error` keeps its own records and is published before sc-runtime-ui

**Status:** Active
**Version:** 1.3.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Added 2026-12-27 (phase-m, architect decision D7; [REQ-SET-0001](requirements.md) states the package name, version and dependencies).

**MUST statements:**

- The `packages/sc-error-ts` folder of the randlee/sc-error repository MUST hold the requirement records of `@synaptic-canvas/sc-error` in its own `packages/sc-error-ts/docs/` folder.
- `@synaptic-canvas/sc-error` 0.2.2 MUST be published to the npm registry before `sc-runtime-ui` is published.
- The pull-request CI of the randlee/sc-error repository MUST run the tests of `@synaptic-canvas/sc-error` with `packages/sc-error-ts` as the working directory.

### Rationale

Owner words, ANC-011: "Yes.  Use same version as sc-error 0.2.0". Architect decision D7: the package keeps its records with it so it can move to the sc-error repository, and `sc-runtime-ui` imports `ScError` from it (REQ-UI-0002), so it is published first. Amended 2026-12-27 (version 1.1.0, architect decision D33): the module is outside the sc-runtime workspace, so the workspace test run does not reach it; one pull-request workflow, `.github/workflows/sc-error-ext.yml`, runs each extension module's tests from its own folder, and this module's track owns its job in it.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`packages/sc-error-ts`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

### Success Criteria

**Acceptance Criteria:**

- [ ] `packages/sc-error-ts/docs/requirements.md` exists and holds every `REQ-SET` record.
- [ ] The npm publish time of `@synaptic-canvas/sc-error` 0.2.2 is earlier than the publish time of the `sc-runtime-ui` package that depends on it.
- [ ] A randlee/sc-error workflow that runs on `pull_request` has a job step that runs `npm test` with `working-directory: packages/sc-error-ts`, and that job passes on the pull request that adds it.

### Related Documents

**Requirements:**

- REQ-SET-0001

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---
