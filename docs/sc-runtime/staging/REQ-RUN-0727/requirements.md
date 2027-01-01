# Requirement: The generated daemon has one extend step

**Status:** Draft  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** pyr  

---

## REQ-RUN-0727: The generated daemon has one extend step

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Every generated project, whether option `ai` is true or false, MUST have exactly one `extend` step in its daemon.
- The `extend` step MUST take the command `Registry`, the `Doctors` registry, the drain token and `config_dir` as inputs and return the extra `OpenApiRouters` the daemon mounts.
- The upgrade guide MUST describe the `extend` step as a change to the generated output of projects generated with option `ai` false.

### Rationale

The `extend` step is the editable consumer extension point of the generated daemon: consumers add operations, doctor checks and routes there instead of editing the rest of the composition. Giving every project the same step, with or without `ai`, keeps generated variants alike. When option `ai` is true, the daemon's single call to `ai::extend` is the permitted Liquid call site that REQ-RUN-0304 lists (location added by D50). Projects generated with `ai` false gain the step, so their generated output changes and upgrading consumers need to be told. Source: hex-arch-1 ruling for fix bead run-phase-n.50 and decision D51 (2026-12-31).

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating the template with `ai` true and with `ai` false yields, in each case, a daemon with exactly one `extend` step.
- [ ] In each generated daemon, the `extend` step's signature takes the command `Registry`, the `Doctors` registry, the drain token and `config_dir`, and the routers it returns are mounted by the daemon.
- [ ] The upgrade guide for the release that first ships the `extend` step describes it as a generated-output change for `ai` false projects.

### Related Documents

**Requirements:**

- REQ-RUN-0304
