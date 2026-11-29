# Non-Functional Requirement: No `hyperlocal`, custom connector or hand-written HTTP

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## NFR-TRN-0002: No `hyperlocal`, custom connector or hand-written HTTP

**Status:** Active  

### Requirement Statement

Definitions: A connector is a type that opens the connection, for example a
`UnixStream`, for a hyper or tower HTTP client. A raw stream is a
`UnixStream` or `TcpStream` that this crate's own code reads or writes
directly.

**MUST statements:**

- The crate `sc-transport` MUST make every client HTTP request over UDS
  through `reqwest` 0.13.
- The crate `sc-transport` MUST make every client HTTP request over TCP
  through `reqwest` 0.13.
- For UDS the crate `sc-transport` MUST use
  `reqwest::ClientBuilder::unix_socket(path)`.

**MUST NOT statements:**

- The crate MUST NOT depend on `hyperlocal`.
- The crate MUST NOT implement its own hyper or tower connector (for example
  a type implementing `tower::Service<Uri>` or hyper-util's `Connect`).
- The crate MUST NOT write HTTP messages on a raw stream.
- The crate MUST NOT parse HTTP messages on a raw stream.

### Rationale

Since reqwest 0.13, `ClientBuilder::unix_socket` sends HTTP over a Unix
socket with no extra crate. An earlier draft of the project assumed
`hyperlocal` or a custom connector was needed; that was factually wrong.
Standard crates used the documented way mean less code to own and review.

### Success Criteria

1. `cargo tree -p sc-transport -e normal --prefix none` and the same command
   with `--features server` each print no line beginning with `hyperlocal `
   (the name followed by a space).
2. `crates/sc-transport/Cargo.toml` declares `reqwest` with version
   requirement `0.13`.
3. Inspection of `crates/sc-transport/src` finds a call to `unix_socket(`,
   no `impl` of a hyper or tower connector trait, and no code that writes an
   HTTP request line (such as `"GET "` or `"HTTP/1.1"`) to a stream.
