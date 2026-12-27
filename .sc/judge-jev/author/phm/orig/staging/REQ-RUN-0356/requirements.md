# Requirement: The rendered `service` crate defines `Stores`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0356: The rendered `service` crate defines `Stores`

**Status:** Active  

### Requirement Statement

Service functions take `&Stores`. A two-store layout's adaptor depends on the store crates whose rows it moves, and `service` depends on the adaptor. A one-store layout has no adaptor, and `service` depends on that store. `daemon` and `cli` do not depend on a store crate. Amended 2026-10-25.

**MUST statements:**

- The generated project's `Stores` struct MUST be defined in the `service` crate.

### Rationale

`service` is the single code path to SQL, so the struct that holds the project's stores lives with the functions that use it.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rn 'struct Stores' crates/` in a rendered project matches only under `crates/service/`.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0354
- REQ-RUN-0355

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19.
