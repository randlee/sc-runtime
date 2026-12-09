# sc-record-attr

A no-op attribute macro that stands in for `sc_lint_attributes::sc_lint`.
`sc-storage` uses it so its `#[sc_record(record("REQ-…"))]` annotations compile
from crates.io. The macro returns the annotated item unchanged; sc-lint reads
the annotations from source.

```toml
sc-lint-attributes = { package = "sc-record-attr", version = ">=0.5" }
```

This crate will be removed once a `sc-lint-attributes` release with
`record(...)` is on crates.io.

MSRV 1.98.1. License: MIT.
