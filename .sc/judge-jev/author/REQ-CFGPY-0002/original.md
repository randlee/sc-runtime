## REQ-CFGPY-0002: The error value is the Rust error's own code and text

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

1. The error value is a `dict` with these keys, each read from the Rust
   `ConfigError` ([REQ-CFG-0004](../sc-config/requirements.md),
   [REQ-CFG-0009](../sc-config/requirements.md)):

   | Key | Value |
   |---|---|
   | `code` | the stable code, for example `CFG.PARSE` |
   | `message` | the `Display` text |
   | `recovery` | the recovery step |
2. The binding contains no code for a single variant. A variant added to
   `ConfigError` later reaches Python with no change to the binding.
3. A key may be added to the error value later. A caller MUST ignore keys
   it does not know.

### Rationale

The Rust error already carries a stable code, a message that names the
file, line or variable at fault, and a recovery step
([ADR-CFG-0001](../sc-config/architecture.md)). Passing those through
keeps one source for them. A caller branches on `code`.

### Success Criteria

1. Python tests trigger a missing required file, a malformed file, two
   files for one stem and an invalid family name, and assert `code`,
   that `message` names the path or name at fault, and that `recovery`
   is not empty.
2. Inspection: `crates/sc-config-py/src` names no `ConfigError` variant.

---

