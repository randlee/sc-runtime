# Requirement: Instance root directory resolution in `sc-transport`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0002: Instance root directory resolution in `sc-transport`

**Status:** Active  

### Requirement Statement

The instance root is the one directory that holds a daemon's run-time files
for one application and one operating-system user: the UDS socket file
`daemon.sock` and the singleton lock file `daemon.lock`.

The public function that returns the default instance root is `instance_root(&AppName) -> Result<PathBuf, TransportError>`.
The crate-private function `instance_root_from_base(&AppName, Option<&Path>)`
is the path builder that receives the per-user base. It is not a facade item.

The public function obtains the base location from the operating system or
environment and calls the one function inside the crate that builds the
default path. This structure is decided in this document.

The default base is decided by sprint a-3:

- Unix: non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`.
- Windows: non-empty `LOCALAPPDATA`.
- The instance root is `<base>/<app>`. `instance_root` does not create the
  directory. The caller creates it.
- An explicit `TransportConfig.instance_root` is used unchanged as the Unix
  default's directory (`<explicit>/daemon.sock`), not as `<explicit>/<app>`.
- Failure is `TransportError::InstanceRootUnavailable`
  (`TRANSPORT.INSTANCE_ROOT_UNAVAILABLE`).

`AppName::new` accepts ASCII `A-Z`, `a-z`, `0-9`, `-`, and `_`, length
1 through 64 bytes. Rejection is `TransportError::InvalidName`
(`APP.INVALID_NAME`). `detail` says whether the name was empty, longer than
64 bytes, or which character was outside that set. The type exposes `as_str`
and `AsRef<str>`. It does not implement `Deref`. Tests load
`tests/fixtures/app-name-vectors.json` and do not embed a second list.

**MUST statements:**

- The crate `sc-transport` MUST expose a public function that takes an
  application name (an [`AppName`](../architecture.md), such as `"my-app"`) and
  returns the default instance root path for that application and the current
  user.
- The default instance root MUST be a per-user location: two different
  operating-system users MUST get different paths for the same application
  name.
- Two different application names MUST give different paths for the same
  user.
- The same application name and user MUST give the same path on every call.
- The function MUST compute the path at run time from the operating system
  or environment.
- Every public function of the crate that uses an instance root (endpoint
  resolution in particular) MUST also accept an explicitly supplied instance
  root path.
- Every public function of the crate that uses an instance root (endpoint
  resolution in particular) MUST use an explicitly supplied instance root
  path unchanged in place of the default when it is supplied.
- Failure to determine the default location MUST be returned as an `Err` of
  the crate's error enum `TransportError`.
- The default path MUST be built by one function inside the crate that
  receives the per-user base location as an input (a path, or "absent").

**MUST NOT statements:**

- The source MUST NOT contain a literal home-directory or temp-directory
  path such as `/tmp` or `/Users/...`.
- The function MUST NOT panic.

### Rationale

The socket and the daemon lock live in the instance root, so the directory
is what identifies "this application's daemon for this user". Daemon and CLI
must derive it the same way or the CLI looks for the socket in the wrong
place. The explicit override exists for tests: every test that touches the
filesystem or starts a daemon must use its own tempdir as instance root so
that tests run in parallel and never touch a developer's real daemon
([NFR-RUN-0005](../../requirements.md)). The path-building function receives
the per-user base location as an input so that the per-user property and the
failure case can be tested without changing the process environment.

### Success Criteria

1. A unit test calls the default resolution twice with the application name
   `"app-a"` and asserts both results are equal.
2. A unit test calls the default resolution with `"app-a"` and `"app-b"` and
   asserts the two paths differ.
3. A unit test supplies an explicit instance root `R` (a tempdir) and asserts
   that endpoint resolution with no other source returns `R/daemon.sock` on
   Unix, that is, `R` is used unchanged and the default is not consulted.
4. Inspection of `crates/sc-transport/src` finds no string literal that
   starts with `/tmp`, `/home`, `/Users` or `C:\`.
5. No test in `crates/sc-transport` creates a file under the default
   instance root; every test that writes files uses a tempdir.
6. A unit test calls the path-building function with the application name
   `"app-a"` and two different per-user base locations `B1` and `B2` (two
   tempdirs) and asserts the two results differ, the first starts with `B1`
   and the second starts with `B2`.
7. A unit test calls the path-building function with the base location
   absent and asserts the result is `Err` with a `TransportError`, with no
   panic.
8. Inspection of `instance_root` finds that the base location is
   `XDG_RUNTIME_DIR` or `HOME` on Unix and `LOCALAPPDATA` on Windows, read
   at run time with `std::env::var_os`.
