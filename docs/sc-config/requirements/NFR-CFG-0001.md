# Non-Functional Requirement: Public API returns `Result<T, ConfigError>`; no panics

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## NFR-CFG-0001: Public API returns `Result<T, ConfigError>`; no panics

**Status:** Active  

### Requirement Statement

Definitions: `sc-config` is the crate under `crates/sc-config`.
`ConfigError` is the crate's public typed error enum
([REQ-CFG-0004](REQ-CFG-0004.md)). `Result<T, ConfigError>` is the Rust
return type that gives the caller either the value, of type `T`, or a
`ConfigError`. Non-test code is the code under `crates/sc-config/src` that
is not inside a `#[cfg(test)]` module. `std::env::vars_os()` and
`std::env::vars()` are the Rust standard-library functions that read the
process environment. The banned panicking constructs are `unwrap`,
`expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, and
panicking `[]` indexing ([NFR-RUN-0009](../../requirements.md)). The
assertion macros are `assert!`, `assert_eq!` and `assert_ne!`.

This item binds all code under `crates/sc-config/src`.

The panic rule for the four library crates of this repository is owned by
[NFR-RUN-0009](../../requirements.md). That rule is the ban on the banned
panicking constructs in code reachable from a public function. There is no
allowance for a commented exception. Test code is exempt. This item applies
that rule to `sc-config` and adds two crate-specific rules, each stricter
than the repository rule and decided in this document: the ban on assertion
macros, and the ban on `std::env::vars()` with the rule to use
`std::env::vars_os()`.

In Rust, `Result<T, ConfigError>` is the discriminated union the design
calls for: the caller receives either the value or a typed error and must
handle both.

Implementations of standard traits on public types (`Display`, `Debug`,
`std::error::Error`, `From`) are not "public methods" for the
`Result<T, ConfigError>` return rule, but the no-panic rule, the ban on
banned panicking constructs, the indexed-access rule and the ban on
assertion macros apply to them.

Code inside `#[cfg(test)]` modules and under `crates/sc-config/tests/` is
exempt from the ban on banned panicking constructs, the indexed-access rule
and the ban on assertion macros.

Decided in this document: Only an operation that can fail returns `Result<T, ConfigError>`.
`Loader::new` stores a validated `AppName` plus the caller's directory and
environment, so it returns `Loader`. `AppName::new` can fail and returns
`Result<AppName, ConfigError>`. [NFR-RUN-0009](../../requirements.md) requires
`Result` of operations that can fail.

**MUST statements:**

- Every public function and public method of `sc-config` that can fail MUST
  return `Result<T, ConfigError>`.
- Where a slice, string, `Vec` or `serde_json::Value` is accessed, the code
  reachable from a public function MUST use `get`, pattern matching or
  iterators.
- Non-test code MUST read the process environment with
  `std::env::vars_os()`.

**MUST NOT statements:**

- A public function or method MUST NOT return `Option` to signal failure.
- A public function or method MUST NOT return a boxed or opaque error
  (`Box<dyn Error>`, `anyhow::Error`).
- A public function or method MUST NOT report failure by printing or
  logging.
- A code path reachable from a public function or method MUST NOT panic, for
  any input: any app name, any directory path, any file content, any
  environment content including variables that are not valid Unicode.
- Code reachable from a public function MUST NOT use a banned panicking
  construct.
- Code reachable from a public function MUST NOT use an assertion macro.
- Non-test code MUST NOT call `std::env::vars()`.

### Rationale

`std::env::vars()` panics on a variable that is not valid Unicode.

The design states this directly for `sc-config`: every method returns a
discriminated union and nothing panics. Configuration is loaded at the top of
`main`, before logging or any error reporting exists. A panic at that point
prints a Rust backtrace to a user whose actual mistake is a typo in a JSON
file, and an agent driving the program gets output it cannot parse. A typed
error lets the generated `main.rs` print one clear line and return an exit
code.

### Success Criteria

1. `grep -rnE
   "\.unwrap\(\)|\.expect\(|panic!|unreachable!|todo!|unimplemented!|assert(_eq|_ne)?!"
   crates/sc-config/src` prints no line outside `#[cfg(test)]` modules, or
   each remaining match is shown by review to be unreachable from a public
   function. A comment on the line is not grounds for accepting a match.
2. Inspection of every `pub fn` in `crates/sc-config/src` that can fail: the
   return type is `Result<_, ConfigError>`. Standard trait implementations
   are outside this check. `Loader::new` cannot fail and returns `Loader`.
   `AppName::new` can fail and returns `Result<AppName, ConfigError>`.
3. Inspection of code reachable from a public function in
   `crates/sc-config/src` finds no `[` index expression on a slice, string,
   `Vec` or `serde_json::Value`.
4. `grep -rn "env::vars()" crates/sc-config/src` returns no match.
5. A test feeds each of these to a `Loader` and asserts the call returns
   `Err(ConfigError)` and does not panic: an empty `default.json`; a
   `default.json` containing the bytes `FF FE 00`; a `default.json` truncated
   mid-object (`{"a":`); a config directory path that does not exist.
6. A test feeds a `default.json` whose top-level value is an array (`[1,2]`)
   plus override `MY_APP__A=1` for app `my-app` and asserts `Err`, no panic.
7. A test feeds override values `{`, `]`, a 1 MB string of `[` characters, and
   the empty value, and asserts each call returns (`Ok` or `Err`) without
   panicking.
8. `cargo test -p sc-config` reports no test that fails with "panicked".
