# Architecture Decision: Products use one standard layer order

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## ADR-CFG-0005: Products use one standard layer order

**Status:** Active  
**Decision Date:** 2026-11-22  

### Context

sc-agent ships several products (CLIs and wheels) that share one folder,
`~/.sc-agent/`, each with its own file.

The problem is that with only `Layers`, each product would choose its own
precedence and its own paths, and products built on `sc-config` would
behave differently.

### Decision

1. The standard order has seven slots, lowest first: defaults, system,
   user, project, local, environment, flags
   ([REQ-CFG-0010](../requirements/REQ-CFG-0010.md)). A project's settings override a
   user's, as in git's system, global, local order.
2. `StandardLayers` enforces it. Consumers choose which slots to fill and
   may insert their own source above a named slot; they cannot reorder
   slots.
3. The family names the folder and each product names its files:
   `~/.<family>/<product>.<ext>` and
   `<project_root>/.<family>/<product>.<ext>`, each overridden by
   `<product>.local.<ext>` in the same folder. `<ext>` is the enabled
   extension found for that stem ([REQ-CFG-0011](../requirements/REQ-CFG-0011.md) item 5).
   There is no per-tool sub-folder: a tool is a product.
4. The consumer passes the home override, system folder and project root.
   `sc-config` derives only the user folder: a consumer-nameable
   `<FAMILY>_HOME` variable relocates it (so several apps and instances
   can share one environment), else `~/.<family>/` from `HOME`, or
   `USERPROFILE` on Windows, in the environment it is given.
5. Products built on `sc-config` use `StandardLayers`. A product that uses
   raw `Layers` says why in its own architecture document. `load` and
   `Loader` remain for the template's `config/` layout
   ([REQ-CFG-0008](../requirements/REQ-CFG-0008.md)).

### Rationale

With only `Layers`, each product would choose its own precedence and its
own paths, and products built on `sc-config` would behave differently.

### Consequences

- Every product's configuration is found in the same places and overrides
  in the same order.
- sc-agent fills defaults, user, local, env (prefix plus aliases such as
  `SC_PROJECT`) and flags, with products `[sc-agent, decidr]`.
- The cost is that a consumer cannot reorder slots, and that a consumer
  must pass the home override, system folder and project root itself.
- The system folder has no built-in location. The crate README and the
  rustdoc of `with_system_dir` recommend `/etc/<family>/` on Unix and
  `%ProgramData%\<family>\` on Windows.

### Alternatives Considered

- A recommended order without enforcement. Rejected: teams then pick and
  choose.
- XDG or `%APPDATA%` user folders. Rejected: one folder,
  `~/.<family>/`, is simpler and is what sc-agent uses.
- Detecting the project root by walking up to `.git`. Rejected: the
  consumer knows its root and passes it.

### Implementation

Enforced by: the success criteria of [REQ-CFG-0010](../requirements/REQ-CFG-0010.md),
run by `cargo test -p sc-config`, and `arch-qa` review for a product using
raw `Layers` without a stated reason.

### Related Documents

Source: owner instruction, 2026-11-22 ("define a recommended order and methods that enforce that order ... if teams pick and choose, all products will work differently"); owner rulings of 2026-11-22 on folders (`~/.<family>/<product>`) and names; owner ruling of 2026-11-28 (no per-tool sub-folder: a tool is a product); owner direction relayed by ai-lead@sc-ai

- [ADR-CFG-0004](ADR-CFG-0004.md): the engine and extension points
- [REQ-CFG-0010](../requirements/REQ-CFG-0010.md)
