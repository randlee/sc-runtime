# Requirement: Default and selected environment source options

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0017: Default and selected environment source options

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The environment-source selection API MUST allow an app to set a default option for each invoker kind.
- For a job with an explicit option, environment-source selection MUST use that option instead of the app's default for its invoker kind.
- The supported options MUST form the inclusion chain map ⊂ map+dotenv ⊂ map+config.
- Selecting map with an empty map MUST retain the existing fast path.

### Rationale

- Apps select defaults appropriate to their invocation workloads; individual jobs can opt into additional sources.
- The nested options preserve the existing empty-map path while permitting directory-based environment inputs.

### Success Criteria

- [ ] Configure different defaults for two invoker kinds and confirm jobs without overrides select their kind's default.
- [ ] Give a job an explicit option different from its kind's default and confirm the explicit option is selected.
- [ ] Confirm map+dotenv includes the map inputs and map+config includes the map+dotenv inputs.
- [ ] Confirm map with an empty map uses the existing fast path.
