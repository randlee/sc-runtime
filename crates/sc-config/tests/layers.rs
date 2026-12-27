//! Engine, provenance and `Loader` preset tests: REQ-CFG-0005, 0007 and 0008.

use super::support;

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use sc_config::{
    AppName, ConfigError, EnvSource, FileSource, Layer, LayerSource, Layers, Loader, Source,
    SourceKind, ValueSource,
};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use support::{TempDir, environment, write_file};

fn val(value: Value) -> ValueSource {
    ValueSource::new(Source::default("test"), value)
}

fn resolved(layers: &Layers) -> Value {
    layers.resolve().unwrap().value
}

#[test]
fn precedence_is_push_order() {
    let forward = Layers::new()
        .push(val(json!({"a": 1, "b": 1})))
        .push(val(json!({"a": 2})));
    assert_eq!(resolved(&forward), json!({"a": 2, "b": 1}));
    let reverse = Layers::new()
        .push(val(json!({"a": 2})))
        .push(val(json!({"a": 1, "b": 1})));
    assert_eq!(resolved(&reverse), json!({"a": 1, "b": 1}));
}

/// Implements only `source` and `load`: the trait has no other required method.
struct Fixed(Option<Layer>);

impl LayerSource for Fixed {
    fn load(&self, _base: &Value) -> Result<Option<Layer>, sc_error::Error> {
        Ok(self.0.clone())
    }
}

fn fixed(value: Value) -> Fixed {
    Fixed(Some(Layer::new(Source::custom("keychain", "login"), value)))
}

#[test]
fn a_consumer_source_contributes_its_value() {
    let layers = Layers::new()
        .push(val(json!({"a": 1})))
        .push(fixed(json!({"b": 2})));
    assert_eq!(resolved(&layers), json!({"a": 1, "b": 2}));
}

#[test]
fn an_absent_source_changes_nothing() {
    let layers = Layers::new().push(val(json!({"a": 1}))).push(Fixed(None));
    let result = layers.resolve().unwrap();
    assert_eq!(result.value, json!({"a": 1}));
    assert_eq!(result.rows().len(), 1);
}

struct Counting {
    calls: Arc<AtomicUsize>,
    fail: bool,
}

impl LayerSource for Counting {
    fn load(&self, _base: &Value) -> Result<Option<Layer>, sc_error::Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            Err(sc_config::codes::source_failed(
                Source::custom("count", "n"),
                "boom",
            ))
        } else {
            Ok(None)
        }
    }
}

#[test]
fn the_first_error_is_returned_and_later_sources_are_not_called() {
    let below = Arc::new(AtomicUsize::new(0));
    let above = Arc::new(AtomicUsize::new(0));
    let layers = Layers::new()
        .push(Counting {
            calls: below.clone(),
            fail: true,
        })
        .push(Counting {
            calls: above.clone(),
            fail: false,
        });
    let error = layers.load::<Value>().unwrap_err();
    assert_eq!(error.code().wire(), "CFG.SOURCE");
    let text = error.to_string();
    assert!(text.contains("count n"), "{text}");
    assert!(text.contains("boom"), "{text}");
    assert_eq!(below.load(Ordering::SeqCst), 1);
    assert_eq!(above.load(Ordering::SeqCst), 0);
}

struct SeesBase(Arc<Mutex<Option<Value>>>);

impl LayerSource for SeesBase {
    fn load(&self, base: &Value) -> Result<Option<Layer>, sc_error::Error> {
        *self.0.lock().unwrap() = Some(base.clone());
        Ok(None)
    }
}

#[test]
fn a_source_sees_the_value_below_it() {
    let seen = Arc::new(Mutex::new(None));
    let layers = Layers::new()
        .push(val(json!({"a": 1})))
        .push(val(json!({"b": 2})))
        .push(SeesBase(seen.clone()));
    layers.resolve().unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(json!({"a": 1, "b": 2})));
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Defaulted {
    port: u16,
}

#[test]
fn an_empty_stack_loads_a_default_struct() {
    let loaded: Defaulted = Layers::new().load().unwrap();
    assert_eq!(loaded, Defaulted::default());
}

thread_local! {
    /// Each test runs on its own thread, so this counter is private to one test.
    static DECODES: Cell<usize> = const { Cell::new(0) };
}

struct Counted;

impl<'de> Deserialize<'de> for Counted {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        DECODES.with(|count| count.set(count.get() + 1));
        Value::deserialize(deserializer).map(|_| Counted)
    }
}

#[test]
fn the_target_type_is_deserialised_once() {
    let layers = Layers::new()
        .push(val(json!({"a": 1})))
        .push(val(json!({"b": 2})))
        .push(val(json!({"c": 3})));
    layers.load::<Counted>().unwrap();
    assert_eq!(DECODES.with(Cell::get), 1);
}

#[test]
fn deserialize_error_lists_files_and_variables_from_the_sources() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.json", r#"{"port":"x"}"#);
    let loader = Loader::new(
        AppName::new("my-app").unwrap(),
        dir.path().to_path_buf(),
        environment(&[("MY_APP__NAME", "n")]),
    );
    let error = loader.load::<Defaulted>().unwrap_err();
    assert!(matches!(
        ConfigError::of(&error),
        Some(ConfigError::Deserialize { .. })
    ));
    let files: Vec<std::path::PathBuf> = support::detail_list(&error, "files")
        .into_iter()
        .map(Into::into)
        .collect();
    let variables = support::detail_list(&error, "variables");
    assert_eq!(files, vec![dir.path().join("default.json")]);
    assert_eq!(variables, vec!["MY_APP__NAME".to_owned()]);
}

#[test]
fn overridden_env_variable_is_still_listed_in_deserialize_variables() {
    let layers = Layers::new()
        .push(EnvSource::new("APP__", environment(&[("APP__PORT", "7")])))
        .push(val(json!({"port": "invalid"})));
    let error = layers.load::<Defaulted>().unwrap_err();
    assert!(matches!(
        ConfigError::of(&error),
        Some(ConfigError::Deserialize { .. })
    ));
    let variables = support::detail_list(&error, "variables");
    assert_eq!(variables, ["APP__PORT"]);
}

#[test]
fn alias_and_prefixed_variables_are_listed_in_application_order() {
    let source = EnvSource::new(
        "APP__",
        environment(&[
            ("ALT_PORT", "invalid"),
            ("APP__PORT", "7"),
            ("APP__NAME", "x"),
        ]),
    )
    .alias("ALT_PORT", ["port"]);
    let error = Layers::new().push(source).load::<Defaulted>().unwrap_err();
    assert!(matches!(
        ConfigError::of(&error),
        Some(ConfigError::Deserialize { .. })
    ));
    let variables = support::detail_list(&error, "variables");
    assert_eq!(variables, ["APP__NAME", "APP__PORT", "ALT_PORT"]);
}

// Provenance (REQ-CFG-0007).

#[test]
fn env_leaf_names_its_variable_and_file_leaf_keeps_the_file() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.json", r#"{"a":{"b":1,"c":2}}"#);
    let layers = Layers::new()
        .push(FileSource::new(dir.path().join("default.json")))
        .push(EnvSource::new(
            "MY_APP__",
            environment(&[("MY_APP__A__B", "3")]),
        ));
    let rows = layers.resolve().unwrap().rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].path, ["a", "b"]);
    assert_eq!(rows[0].source, Source::env("MY_APP__A__B"));
    assert_eq!(rows[0].value, json!(3));
    assert_eq!(rows[1].path, ["a", "c"]);
    assert_eq!(rows[1].source.kind, SourceKind::File);
    assert!(rows[1].source.name.ends_with("default.json"));
    assert_eq!(rows[1].value, json!(2));
}

#[test]
fn a_replaced_leaf_is_gone_from_the_rows() {
    let layers = Layers::new()
        .push(val(json!({"a": {"b": 1}})))
        .push(val(json!({"a": 5})));
    let rows = layers.resolve().unwrap().rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, ["a"]);
}

#[test]
fn merging_an_empty_object_keeps_the_leaves_below() {
    let layers = Layers::new()
        .push(val(json!({"a": {"b": 1}})))
        .push(val(json!({"a": {}})));
    let resolved = layers.resolve().unwrap();
    assert_eq!(resolved.value, json!({"a": {"b": 1}}));
    let rows = resolved.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, ["a", "b"]);
}

#[test]
fn a_custom_source_is_reported_and_rows_serialise() {
    let layers = Layers::new()
        .push(val(json!({"a": 1, "k": 0})))
        .push(fixed(json!({"k": 1})));
    let rows = layers.resolve().unwrap().rows();
    assert_eq!(rows[1].source, Source::custom("keychain", "login"));
    assert_eq!(rows[1].source.to_string(), "keychain login");
    let rendered = serde_json::to_value(&rows).unwrap();
    assert_eq!(rendered[1]["path"], json!(["k"]));
    assert_eq!(rendered[1]["value"], json!(1));
}

#[test]
fn a_required_file_that_is_absent_is_missing_default() {
    let dir = TempDir::new();
    let path = dir.path().join("a.json");
    let error = Layers::new()
        .push(FileSource::new(&path))
        .load::<Value>()
        .unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::MissingDefault { path: reported } => {
            assert_eq!(reported, path.to_string_lossy())
        }
        other => panic!("unexpected {other}"),
    }
}

/// Every exported name is reachable from outside the crate, and `ConfigError`
/// can only be matched with a wildcard arm (REQ-CFG-0009 criterion 2).
#[test]
fn layered_exports_are_usable_from_outside_the_crate() {
    use sc_config::{
        ConfigError, EnvSource, FileSource, Layer, LayerSource, Layers, Resolved, ResolvedRow,
        Slot, Source, SourceKind, StandardContext, StandardLayers, ValueSource,
    };

    fn exported<T>() {}
    exported::<Layers>();
    exported::<FileSource>();
    exported::<EnvSource>();
    exported::<ValueSource>();
    exported::<StandardLayers>();
    exported::<StandardContext>();
    exported::<Layer>();
    exported::<Resolved>();
    exported::<ResolvedRow>();
    exported::<Source>();
    exported::<SourceKind>();
    exported::<Box<dyn LayerSource>>();
    assert_ne!(Slot::User, Slot::Flags);

    let error = ConfigError::UnknownKey {
        path: "a.json",
        key: "b",
    };
    let named = match error {
        ConfigError::UnknownKey { .. } => "unknown key",
        _ => "other",
    };
    assert_eq!(named, "unknown key");
}
