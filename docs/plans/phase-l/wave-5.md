# Phase l, wave 5 design: consumer wheel

No prototype (owner, 2026-12-23). Precedent: crates/sc-config-py (pyo3/maturin cdylib,
pytest, wheel checks). Records: plan.toml track `wheel` record_ids.

- Answer `python_wheel` (bool, default false); schema if/then rejects it unless
  `script_endpoints`; wizard page; key-set tests: ten keys; fixtures python_wheel=true and
  the refused combination; tests/unit test of the conditional rule.
- `template/crates/pyext`: pyo3 cdylib, licence from the answer.

```rust
#[pymodule] fn {{crate_name}}_py(m: &Bound<'_, PyModule>) -> PyResult<()>; // exposes version() and api-types Req/Resp as dicts
#[pyfunction] fn version() -> &'static str;
```

- scripts/pyproject.toml: two whole-file variants selected by the cargo-generate ignore
  list; the wheel variant depends on the pyext package; uv.lock from `uv lock` in `just new`.
- Built with `uv run maturin develop` in generated `just test`; pytest imports the module.
- Rendered ci.yml installs maturin when python_wheel; repo CI installs maturin for the
  python_wheel fixtures; builds run inside `just new` / `just test` (REQ-RUN-0390/0392).
