//! Consumer-defined layers use only the public facade and controlled inputs.
use std::cell::Cell;
use std::rc::Rc;

use sc_config::{ConfigError, Layer, LayerSource, Layers, Source, ValueSource};
use serde_json::{Value, json};

struct KeychainStub {
    layer: Option<Layer>,
    fail: bool,
}

impl LayerSource for KeychainStub {
    fn load(&self, _base: &Value) -> Result<Option<Layer>, ConfigError> {
        if self.fail {
            return Err(ConfigError::SourceFailed {
                origin: Source::custom("keychain", "login"),
                message: "unavailable".into(),
            });
        }
        Ok(self.layer.clone())
    }
}

fn keychain(layer: Layer) -> KeychainStub {
    KeychainStub {
        layer: Some(layer),
        fail: false,
    }
}

#[test]
fn deepest_attribute_wins_and_replacement_removes_stale_leaves() {
    let lower = ValueSource::new(
        Source::default("defaults"),
        json!({"db": {"old": 1, "keep": 2}}),
    );
    let upper = Layer::new(
        Source::custom("keychain", "login"),
        json!({"db": {"keep": 3, "secret": 4}}),
    )
    .replace_at(vec!["db".into()])
    .attribute(vec!["db".into()], Source::custom("group", "db"))
    .attribute(vec!["db".into(), "secret".into()], Source::env("DB_SECRET"));
    let resolved = Layers::new()
        .push(lower)
        .push(keychain(upper))
        .resolve()
        .unwrap();
    assert_eq!(resolved.value, json!({"db": {"keep": 3, "secret": 4}}));
    let rows = resolved.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].path, ["db", "keep"]);
    assert_eq!(rows[0].source, Source::custom("group", "db"));
    assert_eq!(rows[1].path, ["db", "secret"]);
    assert_eq!(rows[1].source, Source::env("DB_SECRET"));
}

#[test]
fn empty_replacement_path_leaves_merge_behavior_unchanged() {
    let lower = ValueSource::new(Source::default("defaults"), json!({"old": 1}));
    let upper =
        Layer::new(Source::custom("keychain", "login"), json!({"new": 2})).replace_at(vec![]);
    let resolved = Layers::new()
        .push(lower)
        .push(keychain(upper))
        .resolve()
        .unwrap();
    assert_eq!(resolved.value, json!({"old": 1, "new": 2}));
    let rows = resolved.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].path, ["new"]);
    assert_eq!(rows[0].source, Source::custom("keychain", "login"));
    assert_eq!(rows[1].path, ["old"]);
    assert_eq!(rows[1].source, Source::default("defaults"));
}

#[test]
fn consumer_file_and_variable_are_reported_on_deserialization_failure() {
    let layer = Layer::new(
        Source::custom("keychain", "login"),
        json!({"port": "invalid"}),
    )
    .read_from("fixture.json".into())
    .attribute(vec!["port".into()], Source::env("APP_PORT"))
    .applied_variable("APP_PORT".into());
    let error = Layers::new()
        .push(keychain(layer))
        .load::<u64>()
        .unwrap_err();
    match error {
        ConfigError::Deserialize {
            files, variables, ..
        } => {
            assert_eq!(files, [std::path::PathBuf::from("fixture.json")]);
            assert_eq!(variables, ["APP_PORT"]);
        }
        other => panic!("unexpected error: {other}"),
    }
}

struct Spy(Rc<Cell<bool>>);

impl LayerSource for Spy {
    fn load(&self, _base: &Value) -> Result<Option<Layer>, ConfigError> {
        self.0.set(true);
        Ok(None)
    }
}

#[test]
fn consumer_error_stops_the_next_source() {
    let called = Rc::new(Cell::new(false));
    let error = Layers::new()
        .push(KeychainStub {
            layer: None,
            fail: true,
        })
        .push(Spy(called.clone()))
        .resolve()
        .unwrap_err();
    assert_eq!(error.code(), "CFG.SOURCE");
    assert!(!called.get());
}
