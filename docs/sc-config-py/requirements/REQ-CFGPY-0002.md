# Requirement: The error value is the Rust error's own code and text

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFGPY-0002: The error value is the Rust error's own code and text

**Status:** Active  

### Requirement Statement

Definitions: The error value is the `<error value>` of the failure form of the result value ([REQ-CFGPY-0001](REQ-CFGPY-0001.md)). The binding is the crate `crates/sc-config-py`. A variant is a variant of the Rust enum `ConfigError`. A caller is Python code that calls `load_standard` or `load_files` ([REQ-CFGPY-0001](REQ-CFGPY-0001.md)).

Key table. Each value is read from the Rust `ConfigError`
([REQ-CFG-0004](../../sc-config/requirements.md),
[REQ-CFG-0009](../../sc-config/requirements.md)):

| Key | Value |
|---|---|
| `code` | the stable code, for example `CFG.PARSE` |
| `message` | the `Display` text |
| `recovery` | the recovery step |

A key may be added to the error value later.

**MUST statements:**

- The error value MUST be a `dict`.
- The error value MUST have every key of the key table.
- The binding MUST read the value of each key of the key table from the Rust `ConfigError`.
- A variant added to `ConfigError` later MUST reach Python with no change to the binding.
- A caller MUST ignore keys it does not know.

**MUST NOT statements:**

- The binding MUST NOT contain code for a single variant.

### Rationale

The Rust error already carries a stable code, a message that names the
file, line or variable at fault, and a recovery step
([ADR-CFG-0001](../../sc-config/architecture.md)). Passing those through
keeps one source for them. A caller branches on `code`.

### Success Criteria

1. Python tests trigger a missing required file, a malformed file, two
   files for one stem and an invalid family name, and assert `code`,
   that `message` names the path or name at fault, and that `recovery`
   is not empty.
2. Inspection: `crates/sc-config-py/src` names no `ConfigError` variant.
