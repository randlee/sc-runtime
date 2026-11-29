# Requirement: `Loader` takes explicit config directory and environment

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0003: `Loader` takes explicit config directory and environment

**Status:** Active  

### Requirement Statement

Definitions: The crate is the `sc-config` crate (`crates/sc-config`). `Loader` is a public type of the crate, and `Loader::load` is the method `Loader::load::<T>()` of `Loader`. `T` is the caller's type, and `T: serde::de::DeserializeOwned` says that `T` implements the `serde` trait `serde::de::DeserializeOwned`. `ConfigError` is the crate's public error enum. The three inputs of a `Loader` are the app name, the config directory and the environment source. The app name is an `AppName`. The config directory is the directory that holds `default.json` and `local.json`. The environment source is the input from which `Loader::load` takes overrides, and an override is an environment-variable override ([REQ-CFG-0002](REQ-CFG-0002.md)). A (variable name, value) pair is the name and the value of one environment variable. The process environment is the environment variables of the running process. The free function `load` is the function `load::<T>(app)` that the crate exports ([REQ-CFG-0001](REQ-CFG-0001.md)). The convenience form is a function that takes the app name `app` as its only argument. The default `Loader` for app name `app` is a `Loader` given app name `app`, the directory `config` resolved against the current working directory, and the process environment. `std::env::vars_os` and `std::env::vars` are the Rust standard-library functions that return the variables of the process environment. A temporary-directory API is a function that returns the path of a temporary directory at run time.

This item covers the `Loader` type of the `sc-config` crate
(`crates/sc-config`).

The environment source may be built in memory, for example from a `Vec` of
pairs.

Setting the environment
or the working directory of a child process with
`std::process::Command::env` and `std::process::Command::current_dir` is
allowed, because it does not change the state of the test process.

The repository-wide rule on literal temporary-directory and home-directory
paths is [NFR-RUN-0005](../../requirements.md): non-test code contains no such literal,
and every test that writes files uses its own temporary directory. Extending
the literal-path ban to this crate's test code is decided in this document.

Using `./config` and the process environment as the defaults of `load` is
decided in this document; the design fixes only the file names
`config/default.json` and `config/local.json`. The call takes
`AppName::new("my-app")`.

Decided: `Loader::new(app: AppName, config_dir: PathBuf, environment: Vec<(OsString, OsString)>) -> Loader`.
The constructor stores those arguments and does not return `Result`.
`Loader::load` and `load` return `Result<T, ConfigError>`. Environment pairs
are `OsString` so a non-Unicode value is reported instead of panicking.

**MUST statements:**

- The crate MUST export a public type `Loader`.
- A `Loader` MUST be given the app name explicitly by the caller.
- A `Loader` MUST be given the config directory (a filesystem path) explicitly
  by the caller.
- A `Loader` MUST be given the environment source explicitly by the caller.
- The environment source MUST be an iterator of (variable name, value) pairs.
- `Loader` MUST expose the method `Loader::load::<T>()`.
- `Loader::load::<T>()` MUST accept any `T: serde::de::DeserializeOwned`.
- `Loader::load::<T>()` MUST return `Result<T, ConfigError>`.
- `Loader::load` MUST read `default.json` from the given config directory.
- `Loader::load` MUST read `local.json` from the given config directory.
- `Loader::load` MUST take overrides from the given environment source.
- `Loader::load` MUST apply the same file merge
  ([REQ-CFG-0001](REQ-CFG-0001.md)) as the free function `load`.
- `Loader::load` MUST apply the same override rules
  ([REQ-CFG-0002](REQ-CFG-0002.md)) as the free function `load`.
- The free function `load::<T>(app)` MUST be the convenience form.
- The free function `load::<T>(app)` MUST behave exactly as the default
  `Loader` for app name `app`.
- When reading the process environment, `load` MUST use `std::env::vars_os`.
- Tests under `crates/sc-config` MUST obtain the tests' directories from a
  temporary-directory API.

**MUST NOT statements:**

- `Loader::load` MUST NOT read `default.json` from anywhere other than the
  given config directory.
- `Loader::load` MUST NOT read `local.json` from anywhere other than the given
  config directory.
- `Loader::load` MUST NOT take overrides from anywhere other than the given
  environment source.
- `Loader::load` MUST NOT read the process environment.
- When reading the process environment, `load` MUST NOT use `std::env::vars`.
- Code in the crate MUST NOT call `std::env::set_var`, in `src/` or in
  tests.
- Code in the crate MUST NOT call `std::env::remove_var`, in `src/` or in
  tests.
- Code in the crate MUST NOT call `std::env::set_current_dir`, in `src/` or
  in tests.
- A file under `crates/sc-config`, code or tests, MUST NOT contain a literal
  temporary-directory path (`/tmp/`).
- A file under `crates/sc-config`, code or tests, MUST NOT contain a literal
  home-directory path (`/home/`, `/Users/`).

### Rationale

`std::env::vars` panics when any variable is not valid Unicode.

The process environment and the current working directory are global to the
process. A test that sets a variable or changes directory races with every
other test in the same binary, and Rust's test runner runs tests in parallel
by default. The repository requires every test that touches the filesystem to
use its own temporary directory and to pass when run in parallel
([NFR-RUN-0005](../../requirements.md)). Passing the directory and the
environment in explicitly makes that possible for this crate's own tests and
for the tests of any program that uses it.

### Success Criteria

1. Inspection: `crates/sc-config/src/lib.rs` exports `AppName`, `Loader`,
   `load` and `ConfigError`.
2. A unit test creates two temporary directories with different
   `default.json` content, builds one `Loader` per directory, and asserts each
   returns its own directory's values.
3. A unit test passes an in-memory environment containing `MY_APP__A=1` to a
   `Loader` for app `my-app` over file value `{"a":0}`, without setting any
   process variable, and asserts the result is `{"a":1}`.
4. A unit test passes an empty in-memory environment and asserts the result
   equals the file value.
5. An integration test covers the free function `load` (the convenience-form rule and the
   `std::env::vars_os` rule of this record). It
   writes `config/default.json` with content `{"a":0}` under a temporary
   directory `D`. It starts a helper executable with `std::process::Command`,
   with `.current_dir(D)` and `.env("MY_APP__A", "1")`. The helper calls
   `sc_config::load::<serde_json::Value>` for `AppName::new("my-app")` and prints the result as
   JSON on standard output. The test asserts the printed value is `{"a":1}`.
   How the helper executable is built (for example a test-only binary target
   of the crate) is left to the implementation.
6. An integration test covers the rule that `Loader::load` takes overrides
   only from the given environment source. It starts a helper executable the same
   way, with `.env("MY_APP__A", "1")` set on the child. The helper builds a
   `Loader` for app `my-app` over a directory whose `default.json` is
   `{"a":0}`, with an empty in-memory environment, and prints the result. The
   test asserts the printed value is `{"a":0}`: a matching variable in the
   process environment is not read.
7. `cargo test -p sc-config` passes with the default parallel test runner,
   and passes when two such commands run at the same time.
8. `grep -rnE "set_var|remove_var|set_current_dir" crates/sc-config` returns
   no match.
9. `grep -rn "env::vars()" crates/sc-config/src` returns no match.
10. `grep -rnE "/tmp/|/home/|/Users/" crates/sc-config` returns no match: no
    fixed temporary or home path in code or tests (the literal-path rule of this record).
