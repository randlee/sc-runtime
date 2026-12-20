# Requirement: Template CI: answers-fixture matrix workflow

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0701: Template CI: answers-fixture matrix workflow

**Status:** Active  

### Requirement Statement

**MUST statements:**

- For each answers fixture, the template CI workflow MUST run one ordered sequence of commands: `just new <dest> --var-file <fixture>` from the repository root, then `just setup`, then `just lint`, then `just test`, then `just build-cli`, then `just build-daemon` inside `<dest>`.
- The template CI workflow MUST fail when any command it runs for an answers fixture exits non-zero.
- For each answers fixture, the template CI workflow MUST run the generated project's daemon-process tests on an isolated machine, as NFR-RUN-0201 defines.

**MUST NOT statements:**

- The template CI workflow MUST NOT write to `<dest>` between two of the commands it runs for an answers fixture.

### Rationale

Every supported option combination is generated, linted and tested on every change. That is what catches a new `rmcp` release, a crate API change or a template edit breaking generated projects before a user meets it. Running the real driver with `--var-file` tests the same path agents and CI users take. This is the "green with no edits" sequence that REQ-RUN-0503 defines for one fixture; this record owns running it for every fixture in CI. The CI runner is the isolated machine the daemon-process tests need.

### Success Criteria

**Acceptance Criteria:**

- [ ] A workflow file under `.github/workflows/` contains a job that runs `just new` with `--var-file`, then `just setup`, then `just lint`, then `just test`, then `just build-cli`, then `just build-daemon` in the generated directory. `just build-cli` includes `cargo tree -p <project>-cli -e normal --prefix none`. `just test` includes the observability grep from the implementation notes. `just build-daemon` includes `cargo tree -p <project>-daemon -e normal --prefix none` and the normal-dependency ancestry check from REQ-RUN-0503 criterion 6. Those checks run because the job runs the recipes; they are not a separate manual step.
- [ ] A matrix entry whose command exits non-zero turns that entry red.
- [ ] Each matrix entry runs the generated project's daemon-process tests on its GitHub-hosted CI runner.
- [ ] No step of the job between `just new` and the last command writes a file under `<dest>`.

### Implementation Notes

The template CI workflow is a GitHub Actions workflow file under `.github/workflows/`, and it tests the template by generating real projects from the answers fixtures, the files matching `wizard/fixtures/*.json`. `just new` runs from the repository root; `just setup`, `just lint`, `just test`, `just build-cli` and `just build-daemon` each run inside the generated project at `<dest>`, and no step writes to `<dest>` between them, so `<dest>` is green with no edits. This record's commands are the `just` recipes listed in its MUST statements. The daemon-process tests are the tests that start the generated `daemon` binary; the CI runner is the isolated machine they need. `just new` runs the generation driver `scripts/new_project.py` without the wizard, and renders each project with `cargo generate`. Conditional `ignore`, `exclude`, and a values file that runs with no prompt are recorded in Active ADR-RUN-0402; Sprint a-1 proved them (rows V3a, V3b, V4a and V4b of REQ-RUN-0102). `just setup` installs the sc-lint 0.8.4 consumer and is not a source edit. `just test` includes the observability grep: rendered `crates/daemon` requires `sc-observability` at exact registry 1.5.0 under ADR-RUN-0017, does not require `sc-observability-otlp`, and the logging-crate token does not match `sc-observability-types`. `just build-cli` includes `cargo tree -p <project>-cli -e normal --prefix none` (amended 2026-10-25). `just build-daemon` includes `cargo tree -p <project>-daemon -e normal --prefix none` and the normal-dependency ancestry check required by REQ-RUN-0503 criterion 6; it fails for any `tempdir`, any direct daemon `tempfile` edge, or any `tempfile` ancestry outside the qualified `sc-cron` private Python scratch path (amended by the explicitly approved selected-cron clarification of 2026-11-06).

**Key Considerations:**

- OPEN: the workflow file name is not decided.
- Split 2026-12-19 by concern: the matrix rules are in REQ-RUN-0368, crate resolution in REQ-RUN-0369, fixture services and tools in REQ-RUN-0370, the pull-request trigger in REQ-RUN-0371 and the excluded tools in REQ-RUN-0372.

### Related Documents

Records not yet imported: NFR-RUN-0201 (docs/staging/NFR-RUN-0201/requirements.md on plan/phase-j-sc-runtime), REQ-RUN-0503, REQ-RUN-0102 (docs/requirements.md) and ADR-RUN-0402 (docs/architecture.md).

**Requirements:**

- NFR-RUN-0010
- REQ-RUN-0368
- REQ-RUN-0369
- REQ-RUN-0370
- REQ-RUN-0371
- REQ-RUN-0372

**Architecture Decisions:**

- ADR-RUN-0017
