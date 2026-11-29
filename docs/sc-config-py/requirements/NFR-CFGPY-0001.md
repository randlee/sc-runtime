# Non-Functional Requirement: Wheel tags and platforms

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## NFR-CFGPY-0001: Wheel tags and platforms

**Status:** Active  

### Requirement Statement

Definitions: The crate is `crates/sc-config-py`. The wheel is the wheel built from the crate. maturin is the command-line tool that builds Python wheels from a Rust crate. PyO3 is the Rust library `pyo3` for writing Python extension modules. `abi3-py311` is the `pyo3` cargo feature that builds against Python's stable ABI for Python 3.11 and later. An sdist is a Python source distribution, an archive of the source that the wheel is built from. The allowed dependencies are `sc-config`, `pyo3` and `serde_json`. `cp311-abi3` is the wheel tag for CPython 3.11 and later on the stable ABI. An asset is a file attached to the GitHub Release. In an asset name, `<version>` is the version of the wheel and `<platform>` is one of the platforms. `publish = false` is the `[package]` setting in `crates/sc-config-py/Cargo.toml` that stops cargo from publishing the crate to a registry. The platforms are `manylinux_2_28_x86_64`, `manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`, `win_amd64` and `win_arm64`.

The asset names and the checksum file are set so that the checksum-verified
install used by plan-anchor's `install_sc_decidr_ci.py` works unchanged apart
from the names. The crate reaches users only as a wheel.

**MUST statements:**

- Wheels MUST be built with maturin against PyO3 `abi3-py311`.
- Wheels MUST be tagged `cp311-abi3`.
- One wheel MUST be built per platform.
- An sdist MUST be built.
- The wheel MUST enable `sc-config`'s `yaml` feature.
- The wheel MUST enable `sc-config`'s `toml` feature.
- Asset names MUST be `sc_config-<version>-cp311-abi3-<platform>.whl`.
- The assets MUST be published with a `checksums.txt` of SHA-256 lines.
- The crate MUST be `publish = false`.
- The `[dependencies]` table of `crates/sc-config-py/Cargo.toml` MUST contain exactly the allowed dependencies ([REQ-RUN-0005](../../requirements.md) item 4).

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern.

### Success Criteria

1. The release workflow produces exactly the six wheels and the sdist,
   with the asset names this record requires.
2. Each wheel installs with `pip install --no-index` on its platform and
   `import sc_config` loads a YAML file there.
