# Requirement: YAML and TOML input limits and typed errors

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0012: YAML and TOML input limits and typed errors

**Status:** Active  

### Requirement Statement

Definitions: `Parse` is `ConfigError::Parse`, a variant of the `sc-config`
error enum `ConfigError`. In a statement below, an input that MUST be a
value is loaded as that value, and an input that MUST be `Parse` makes the
load of its file return `Parse`. The YAML 1.2 core schema is the schema
named Core Schema in the YAML 1.2 specification; it sets whether an
unquoted YAML scalar is null, a boolean, an integer, a float or a string.
A scalar is one YAML value that is not a mapping and not a sequence. A
timestamp-looking scalar is an unquoted scalar written as a date or as a
date and time, for example `2001-12-14`. A document is one YAML document;
a line `---` separates two documents in one file. A YAML alias is a
reference to a value written earlier in the same file, an alias use is one
such reference, and alias expansion replaces each alias use with the value
it refers to. The library is `serde-saphyr`, the YAML parser crate that
`sc-config` uses. `serde_saphyr::Budget` is the type of the library that
holds its parsing limits, and the library's default budget is the limits
that type holds by default. The alias limit is at most 64 alias uses per
file, set through `serde_saphyr::Budget`. The other limits are the limits
of the library's default budget other than the alias limit, for example
its node, event and total-scalar-size limits. A YAML tag is a type marker
written on a value, for example `!!binary`; the core-schema tags are the
tags that the YAML 1.2 core schema defines. A mapping is a YAML collection
of keys and values, and a table is a TOML collection of keys and values.
`serde_json` is the Rust crate that reads JSON files, and
`serde_json::Value` is its type for one JSON value, the type that every
file is converted to before merging. The values that `serde_json::Value`
cannot hold are YAML or TOML `inf`, `-inf` and `nan`, and an integer
outside `i64` and `u64`, the signed and unsigned 64-bit integer types of
Rust. RFC 3339 is the internet standard for writing a date and time as
text; the RFC 3339 string of the TOML value `1979-05-27T07:32:00Z` is
`"1979-05-27T07:32:00Z"`.

This item covers the content rules for YAML and TOML files. Each failure
below is `ConfigError::Parse` with the file path, the line and column the
parser reports (1-based; `0` when the parser gives none), and a message
naming the rule.

The values of the other limits of the library's default budget are the
library's and are not part of this crate's contract. TOML keys are always
strings. JSON duplicate-key handling and JSON nesting depth are unchanged:
the two JSON statements below state what `serde_json` does today.

**MUST statements:**

- YAML MUST be read with the YAML 1.2 core schema.
- YAML `yes`, `no`, `on`, `off` and their capitalised forms MUST be
  strings.
- YAML `0123` MUST be the integer `123`.
- YAML `~` MUST be null.
- YAML `null` MUST be null.
- A timestamp-looking YAML scalar MUST be a string.
- A YAML file MUST hold exactly one document.
- An empty YAML file MUST be `Parse`.
- A second document in a YAML file MUST be `Parse`.
- YAML aliases MUST be allowed within the alias limit.
- Exceeding the limit of 64 alias uses per file MUST be `Parse`.
- When a YAML file is read, the other limits MUST also apply.
- A breach of a limit of the library's default budget other than the alias
  limit MUST be reported as `Parse`.
- YAML merge keys (`<<`) MUST be `Parse`.
- YAML tags other than the core-schema tags MUST be `Parse`.
- A mapping key that is not a string MUST be `Parse`, in YAML.
- A duplicate key in one YAML mapping MUST be `Parse`.
- A duplicate key in one TOML table MUST be `Parse`.
- For a duplicate key in a JSON file, `serde_json` MUST keep the last value
  (Success Criteria item 6).
- A value that `serde_json::Value` cannot hold MUST be `Parse`.
- A TOML date MUST become its RFC 3339 string.
- A TOML time MUST become its RFC 3339 string.
- A TOML date-time MUST become its RFC 3339 string.
- Nesting depth in YAML, counted after alias expansion, MUST be at most 64.
- Nesting depth in TOML MUST be at most 64.
- Nesting deeper than 64 in YAML MUST be `Parse`.
- Nesting deeper than 64 in TOML MUST be `Parse`.
- For JSON nesting depth, `serde_json`'s own recursion limit of 128 MUST
  apply.

### Rationale

YAML 1.1 typing silently turns `NO` into `false`. Aliases can expand a
small file into a very large value, so expansion is capped. Rejecting
values that `serde_json::Value` cannot hold keeps the one merged value
exact. The limits this item states are fixed numbers so tests and
consumers can rely on them; no consumer has asked to change them.

### Success Criteria

1. `country: NO`, `flag: yes`, `id: 0123` and `when: 2001-12-14` load as
   `"NO"`, `"yes"`, `123` and `"2001-12-14"`.
2. A file with `---` separating two documents, and an empty file, return
   `Parse`.
3. A file with 65 alias uses, and a file nested 65 deep after expansion,
   return `Parse`; 64 of each loads.
4. A `<<` merge key, a `!!binary` tag and a key `1: a` each return `Parse`.
5. A duplicate key returns `Parse` in YAML and in TOML.
6. A JSON file `{"a":1,"a":2}` loads `a` = `2` (existing behaviour,
   unchanged).
7. YAML `.inf`, TOML `nan` and YAML `18446744073709551616` each return
   `Parse`.
8. TOML `d = 1979-05-27T07:32:00Z` loads as the string
   `"1979-05-27T07:32:00Z"`.
