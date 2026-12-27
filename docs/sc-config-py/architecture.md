# `sc-config-py` Architecture

**ID Range:** ADR-CFGPY-0001  
**Status:** Draft  
**Created:** 2026-11-29  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

---

Decisions for `crates/sc-config-py`, the Python binding of `sc-config`.
Its requirements are in [`requirements.md`](requirements.md). Only
**Status: Active** ids are binding.

## ADR-CFGPY-0001: The wheel is a thin binding that returns result values

**Status:** Active  
**Version:** 1.1.1  
**Last Updated:** 2026-12-27  
**Decision Date:** 2026-11-29  
Source: Owner, 2026-11-28 ("typed errors as values" means following Rust's `Result<T, E>`) and 2026-11-29 (the wheel is an easy, tested interface to the Rust code, not a layer of code that needs infrastructure; no wrapper types). Reference implementation: the sc-decidr wheel, `crates/sc-agent-py` in sc-agent.

Amended 2026-12-27 (owner, phase-m, decision D14 and ANC-008): the error in a
failure result is the sc-error-py `ScError` built from the Rust error
([REQ-CFGPY-0002](requirements.md) 2.0.0), not a `dict` of the binding's own.
Decision 2 and the consequences are restated, and the Rationale section is
added.

### Context

The first build of this wheel added a result class, an error class with
one property per error field, an exception type, its own argument parser,
its own conversion between Python and JSON values, panic catching, and a
cargo feature and second wheel that existed only to test those. None of
that is in `sc-config`.

The problem is how a Python caller receives the result and the error of an
`sc-config` call. Two forces pull on it: the owner's rule that typed errors
are values, following Rust's `Result<T, E>`, and the owner's rule that the
wheel is an easy, tested interface to the Rust code rather than a layer of
code that needs its own infrastructure and wrapper types.

### Decision

1. A binding function does three things: read its arguments, call the
   same `sc-config` functions a Rust caller would, and return the
   `Result<T, ConfigError>` as a result value.
2. The result value is a plain `dict`: `{"ok": True, "value": ...}` or
   `{"ok": False, "error": <ScError>}`
   ([REQ-CFGPY-0001](requirements.md)). The error is the sc-error-py
   `ScError` built from the Rust failure's `sc_error::Error`
   ([REQ-CFGPY-0002](requirements.md)); the binding builds no error value
   of its own.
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

### Rationale

The owner's rule is errors as values that follow Rust's `Result<T, E>`, and
the wheel is a tested interface to the Rust code, not a layer of its own.
Every rule added to the binding would be code that Rust callers do not get
and that the binding must test. `ScError` is the error value sc-error-py
already provides from an `sc_error::Error` (phase-m ANC-008), so using it
keeps one error form for Rust and Python.

### Consequences

- A new `ConfigError` variant, a new file format or a new layer reaches
  Python without a change to the binding.
- A Python caller does not get one attribute per `ConfigError` field. It
  gets the `ScError` attributes, including the code and the message, which
  names the file, line or variable.
- The wheel depends on `sc-error` and `sc-error-py`
  ([NFR-CFGPY-0003](requirements.md)).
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
