# Requirement: `ConfigError` variants name the file or variable at fault

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0004: `ConfigError` variants name the file or variable at fault

**Status:** Active  

### Requirement Statement

Definitions: `ConfigError` is the public error enum of the `sc-config` crate, and a variant is a variant of `ConfigError`. The failure table is the table below. A failure is one row of the failure table, and a failure is named by the number in the row's first column, so failure 3 is the row numbered 3. The listed data of a failure is the entry in the third column of the failure's row. `default.json` and `local.json` are the two files in the config directory, and a required file is a file that failure 1 names as required. "File not found" for a required file is failure 1, every other I/O error is failure 2. `std::fmt::Debug`, `std::fmt::Display` and `std::error::Error` are traits of the Rust standard library. The `Display` text of a variant is the text that the variant's `std::fmt::Display` implementation writes. The carried name of a variant is the file path or the variable name that the variant carries. The line and the column of failure 3 are the line and the column that the failure 3 variant carries. `std::io::Error` and `std::io::ErrorKind` are the Rust standard-library types for an I/O error and for the kind of an I/O error.

This item covers the public error enum `ConfigError` of the `sc-config` crate
(`crates/sc-config`). It is the error type of `load` and of `Loader::load`.
The variants added to it, and its `#[non_exhaustive]` attribute, are stated in
[REQ-CFG-0009](REQ-CFG-0009.md).

The failure table:

| # | Failure | Data the variant MUST carry |
|---|---|---|
| 1 | a required file does not exist; for `load` and `Loader` the required file is `default.json` in the config directory | the full path that was looked for |
| 2 | `default.json` or `local.json` exists but cannot be read (for example permission denied, or the path is a directory) | the file path |
| 3 | a file's content is not valid in the format its `FileSource` parses ([REQ-CFG-0011](REQ-CFG-0011.md)); this includes content that is not valid UTF-8 | the file path, and the line and column reported by the parser of that format; for JSON these are `serde_json::Error::line()` and `column()` |
| 4 | an environment override cannot be applied because its key path passes through a value that is not a JSON object | the full environment variable name |
| 5 | the merged document does not deserialise into the caller's type `T` | the message of the `serde_json::Error`, the paths of the files that were read, and the names of the environment variables that were applied |

Decided: The five load failures are `MissingDefault { path }`,
`Read { path, source }` where `source` is `std::io::Error`,
`Parse { path, line, column, message }`, `Override { variable }`, and
`Deserialize { message, files, variables }`. Name construction adds
`InvalidName { name }` with code `APP.INVALID_NAME`. A prefix-matching
non-Unicode environment entry adds `NonUnicode { variable }`. Stable codes
and recovery steps are the error inventory in
[ADR-CFG-0001](../adr/ADR-CFG-0001.md).

**MUST statements:**

- `ConfigError` MUST have one distinct variant for each failure in the failure
  table.
- Each `ConfigError` variant for a failure in the failure table MUST carry the
  listed data as typed fields.
- A `local.json` that exists but cannot be read MUST produce failure 2.
- Failure 1 and failure 2 MUST be distinct variants.
- `ConfigError` MUST implement `std::fmt::Debug`.
- `ConfigError` MUST implement `std::fmt::Display`.
- `ConfigError` MUST implement `std::error::Error`.
- The `Display` text of every `ConfigError` variant MUST contain the carried
  name of the variant.
- The `Display` text of failure 3 MUST contain the line.
- The `Display` text of failure 3 MUST contain the column.

**SHOULD statements:**

- The failure 2 variant SHOULD also carry the underlying `std::io::Error` or
  the `std::io::ErrorKind` of the underlying `std::io::Error`.

**MUST NOT statements:**

- A missing `local.json` MUST NOT produce an error.
- A `ConfigError` variant for a failure in the failure table MUST NOT carry
  the listed data only inside a message string.
- A `local.json` that exists but cannot be read MUST NOT be skipped.

### Rationale

Failure 5 lists contributing files and variables because the type mismatch
is found in the merged document, where the origin of a value is no longer
known.

A configuration error is the first failure a new user meets, and in a
generated project `main.rs` prints this error to the terminal and exits before
any logging exists. "Invalid config" with no file or key leaves the user
searching two files and the environment. Naming the file, the position or the
variable turns the message into a fix. Distinct variants with typed fields let
a calling program branch on the failure, for example to print a hint that
`config/default.json` must be run from the project root, without parsing
message text.

### Success Criteria

All tests live in `crates/sc-config` and use a `Loader` with a temporary
directory and an in-memory environment.

1. A test with an empty config directory asserts `Err` with the failure 1
   variant and that the carried path ends with `default.json`.
2. A test in which `default.json` is a directory (not a file) asserts `Err`
   with the failure 2 variant carrying that path.
3. A test in which `local.json` is a directory asserts `Err` with the failure
   2 variant carrying the `local.json` path.
4. A test with `default.json` content `{"a": 1,\n  "b": }` asserts `Err` with
   the failure 3 variant, the `default.json` path, and line `2`.
5. A test with a valid `default.json` and `local.json` content `{` asserts
   `Err` with the failure 3 variant carrying the `local.json` path. A second
   case with `default.json` containing the bytes `FF FE 00` asserts the
   failure 3 variant carrying the `default.json` path.
6. A test with file value `{"a":1}` and variable `MY_APP__A__B=2` for app
   `my-app` asserts `Err` with the failure 4 variant carrying the name
   `MY_APP__A__B`.
7. A test with file value `{"port":"not-a-number"}`, a `local.json` of `{}`,
   variable `MY_APP__NAME=x`, and target struct `{ port: u16, name: String }`
   asserts `Err` with the failure 5 variant, that the carried file list
   contains both file paths, and that the carried variable list contains
   `MY_APP__NAME`.
8. For each of the five errors produced above, a test asserts that
   `to_string()` contains the carried file path or variable name, and for
   failure 3 the line number.
9. A compile-time test asserts `ConfigError: std::error::Error`, for example
   `fn assert_error<E: std::error::Error>() {}` called with `ConfigError`.
