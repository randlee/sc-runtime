# Requirement: The rendered `service` crate defines `Stores`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-31  
**Owner:** Rand Lee  

---

## REQ-RUN-0356: The rendered `service` crate defines `Stores`

**Status:** Active  

### Requirement Statement

Service functions take `&Stores`. A two-store layout's adaptor depends on the store crates whose rows it moves, and `service` depends on the adaptor. A one-store layout has no adaptor, and `service` depends on that store. `daemon` and `cli` do not depend on a store crate. Amended 2026-10-25.

**MUST statements:**

- The generated project's `Stores` struct MUST be defined in the `service` crate.
- In every DB-backed layout, the `Stores` struct MUST provide one public accessor, with the same name in every layout, that returns its existing shared database handle.

### Rationale

`service` is the single code path to SQL, so the struct that holds the project's stores lives with the functions that use it. The shared-handle accessor lets extensions of the generated daemon, the `ai` code among them, use the same database pool as the service; one name across layouts means extension code does not change with the layout. The accessor changes the generated output of projects generated with option `ai` false, so the upgrade guide describes it. Accessor added 2026-12-31 (hex-arch-1 ruling for fix bead run-phase-n.50, decision D51).

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rn 'struct Stores' crates/` in a rendered project matches only under `crates/service/`.
- [ ] In a project rendered with each DB-backed layout, `Stores` has exactly one public method returning the shared database handle, and that method has the same name in every layout.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0354
- REQ-RUN-0355

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19.
