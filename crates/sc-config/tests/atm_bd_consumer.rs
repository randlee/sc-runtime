//! atm-bd PR #37 consumer paths, pinned to 17833085392536df0fb22ba2d74a9aa62171d4b1.
//! See fixtures/atm_bd/sources.json for source paths and the develop distinction.
#![cfg(feature = "toml")]

use sc_config::{FileSource, Layers};
use serde_json::Value;
use std::path::Path;

fn assert_consumer_load(name: &str, expected: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/atm_bd")
        .join(name);
    // Same Layers/FileSource entry point as phase_config.rs and plugin.rs.
    let value: Value = Layers::new()
        .push(FileSource::new(&path))
        .load()
        .unwrap_or_else(|error| panic!("atm-bd {name}: {error}"));
    assert_eq!(value, serde_json::from_str::<Value>(expected).unwrap());
}

#[test]
fn atm_bd_phase_toml_loads_into_json_value() {
    assert_consumer_load("phase.toml", include_str!("fixtures/atm_bd/phase.json"));
}

#[test]
fn atm_bd_profile_toml_loads_into_json_value() {
    assert_consumer_load("profile.toml", include_str!("fixtures/atm_bd/profile.json"));
}
