# Non-Functional Requirement: `sc-config` API is synchronous in v0.1

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## NFR-CFG-0003: `sc-config` API is synchronous in v0.1

**Status:** Active  

### Requirement Statement

Definitions: The crate `sc-config` is the code under
`crates/sc-config/src`. Synchronous means that a call does its work and
returns on the calling thread. An `async fn` is a Rust function declared
with the `async` keyword, an `.await` is the Rust expression that waits for
the result of one, and a `Future` is the Rust standard-library type of the
value that an `async fn` returns. Change notification is a callback,
channel or subscription through which the crate tells a caller that
configuration changed. A thread is an operating-system thread, started in
Rust with `thread::spawn`. A task is a unit of work started on an async
runtime such as `tokio`.

This item binds all code under `crates/sc-config/src` for the first release
(v0.1).

A call
to `load` or `Loader::load` reads the files, applies the overrides,
deserialises, and returns on the calling thread.

Automatic reloading, change notification and async interop are out of
scope for v0.1.

**MUST statements:**

- Every public function and method of `sc-config` MUST be synchronous.

**SHOULD statements:**

- If automatic reloading, change notification and async interop are built
  later, automatic reloading, change notification and async interop SHOULD
  go into a separate crate, possibly named `sc-config-tokio`, that depends
  on `sc-config`.

**MUST NOT statements:**

- The crate `sc-config` MUST NOT contain an `async fn`.
- The crate `sc-config` MUST NOT contain an `.await`.
- The crate `sc-config` MUST NOT contain a public function that returns a
  `Future`.
- The crate `sc-config` MUST NOT watch files for changes.
- The crate `sc-config` MUST NOT reload configuration after a load has
  returned.
- The crate `sc-config` MUST NOT offer change notification.
- The crate `sc-config` MUST NOT spawn threads.
- The crate `sc-config` MUST NOT spawn tasks.

### Rationale

The design records automatic reloading, change notification and async interop
as a note for later, possibly as a separate `sc-config-tokio` crate, and
states they are not in the initial plan. Building them now would bring an
async runtime and a file watcher into every program that reads its
configuration once at start-up, which is every current user. A synchronous
function can be called from `main` before a runtime exists and from inside an
async `main` alike.

### Success Criteria

1. `grep -rnE "async fn|\.await|impl Future|dyn Future" crates/sc-config/src`
   returns no match.
2. `grep -rn "thread::spawn" crates/sc-config/src` returns no match, and
   `grep -nE "tokio|async-std|futures|notify" crates/sc-config/Cargo.toml`
   returns no match.
3. A test calls `Loader::load` from a plain `#[test]` function with no async
   runtime and asserts it returns `Ok`.
4. A test loads, then rewrites `default.json` with a different value, and
   asserts the value returned by the first load is unchanged and that a second
   explicit load returns the new value.
