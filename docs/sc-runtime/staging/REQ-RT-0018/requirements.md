## REQ-RT-0018: `run` loads no configuration

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

`run` takes the `DaemonConfig` passed to `builder` (step 1 of [REQ-RT-0016](../REQ-RT-0016/requirements.md)). Honouring the `SC_ENDPOINT` override through the `sc-transport` endpoint resolver is not loading configuration ([REQ-RT-0008](../../requirements.md)).

**MUST NOT statements:**

- `run` MUST NOT read a config file to load configuration.
- `run` MUST NOT read an environment variable to load configuration.

### Rationale

The project loads its configuration with `sc-config` before the builder ([REQ-RT-0015](../REQ-RT-0015/requirements.md)), so one loader decides every value and `run` cannot diverge from it.

The crate-wide rule (no config file, no `sc_config::load`, no environment variable other than `SC_ENDPOINT` anywhere in `sc-runtime`) is [NFR-RT-0006](../NFR-RT-0006/requirements.md); this record keeps the rules for `run`.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `run` in `crates/sc-runtime` finds no read of a config file and no environment-variable read other than `SC_ENDPOINT` through the `sc-transport` endpoint resolver.

### Dependencies

**Related:**

- NFR-RT-0006 — the crate-wide rule against loading configuration.

---
