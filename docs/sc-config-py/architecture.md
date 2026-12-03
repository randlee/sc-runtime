# `sc-config-py` Architecture

**ID Range:** ADR-CFGPY-0001  
**Status:** Draft  
**Created:** 2026-11-29  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Decisions for `crates/sc-config-py`, the Python binding of `sc-config`.
Its requirements are in [`requirements.md`](requirements.md). Only
**Status: Active** ids are binding.

## ADR-CFGPY-0001: The wheel is a thin binding that returns result values

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-11-29  
Source: Owner, 2026-11-28 ("typed errors as values" means following Rust's `Result<T, E>`) and 2026-11-29 (the wheel is an easy, tested interface to the Rust code, not a layer of code that needs infrastructure; no wrapper types). Reference implementation: the sc-decidr wheel, `crates/sc-agent-py` in sc-agent.

### Context

The first build of this wheel added a result class, an error class with
one property per error field, an exception type, its own argument parser,
its own conversion between Python and JSON values, panic catching, and a
cargo feature and second wheel that existed only to test those. None of
that is in `sc-config`.

### Decision

1. A binding function does three things: read its arguments, call the
   same `sc-config` functions a Rust caller would, and return the
   `Result<T, ConfigError>` as a result value.
2. The result value is a plain `dict`: `{"ok": True, "value": ...}` or
   `{"ok": False, "error": {...}}`
   ([REQ-CFGPY-0001](requirements.md)). The error is a `dict` built from
   the Rust error's own `code`, `Display` text and recovery step
   ([REQ-CFGPY-0002](requirements.md)).
3. The binding defines no class and no exception, has no code for a
   single error variant, and converts no values itself: values cross the
   boundary as JSON text.
4. PyO3 declares the keyword arguments. The binding has no argument
   parser.
5. The binding has no cargo feature. Behaviour that Python cannot reach
   is tested in `sc-config`, in Rust. No test needs a special build of
   the wheel.
6. A rule or a check that belongs to configuration loading goes into
   `sc-config`, where Rust callers get it too, not into the binding.

### Consequences

- A new `ConfigError` variant, a new file format or a new layer reaches
  Python without a change to the binding.
- A Python caller does not get one attribute per error field. It gets the
  code and the message, which names the file, line or variable. A key can
  be added to the error value later (REQ-CFGPY-0002, the paragraph on a
  key added later and the bullet on keys the caller does not know).
- A Rust panic surfaces as PyO3's `PanicException`. `sc-config` does not
  panic on input ([NFR-CFG-0001](../sc-config/requirements.md)), so a
  panic is a bug and is not turned into a configuration error.

### Alternatives Considered

- A `Result` class with `is_ok`, `is_err` and `unwrap`, and a typed
  `Error` class. Rejected by the owner: wrapper types that exist in
  neither Rust nor the sc-decidr wheel.
- Raising an exception on failure. Rejected: the owner's rule is errors
  as values.
- Hand-written conversion between Python objects and `serde_json::Value`.
  Rejected: Python's `json` module and `serde_json` already do it.

Enforced by: the inspection criteria of
[REQ-CFGPY-0001](requirements.md) (criterion 5) and
[REQ-CFGPY-0002](requirements.md) (criterion 2), and architecture review.

Related: [ADR-CFG-0001](../sc-config/architecture.md),
[ADR-RUN-0022](../architecture.md).

## Explicit file loading

`load_standard` uses `StandardLayers` for the standard slots and paths.
`load_files` uses raw `Layers` because its caller supplies an ordered list of
explicit paths rather than products in standard folders. It adds defaults
first, then the files in caller order, then environment prefixes in caller
order; later sources override earlier ones. This preserves the explicit-file
API in REQ-CFGPY-0001 without adding standard-folder discovery
([ADR-CFG-0005 decision 5](../sc-config/architecture.md#adr-cfg-0005-products-use-one-standard-layer-order)).
