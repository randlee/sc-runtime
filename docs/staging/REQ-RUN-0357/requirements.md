# Requirement: Generated features `cron` and `monty` of the rendered daemon

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0357: Generated features `cron` and `monty` of the rendered daemon

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The generated feature `cron` MUST enable the generated daemon's optional dependency on `sc-cron`.
- The generated feature `monty` MUST enable the generated feature `cron`.
- The generated feature `monty` MUST enable the `sc-cron/monty` feature.

**MUST NOT statements:**

- Building the generated daemon with its default features MUST NOT enable the generated feature `cron`.

### Rationale

Optional cron is embedding policy: a project that does not schedule jobs does not compile `sc-cron`, and Monty is only useful with the scheduler. Because `monty` enables `cron`, a default build that enables neither `cron` nor `monty` is the one the last statement allows.

### Success Criteria

**Acceptance Criteria:**

- [ ] With default features, the rendered daemon's normal tree contains no `sc-cron`.
- [ ] `--features cron` adds `sc-cron` without Monty.
- [ ] `--features monty` adds `sc-cron/monty`.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0354

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19.
