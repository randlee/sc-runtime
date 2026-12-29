//! Environment and alias paths share the same bound before constructing JSON.

use sc_config::{ConfigError, EnvSource, Layers};

fn source(alias: bool, count: usize) -> (EnvSource, String) {
    let path = vec!["a"; count];
    let variable = if alias {
        "EXACT".to_owned()
    } else {
        format!("SC_{}", path.join("__"))
    };
    let source = EnvSource::new("SC_", vec![(variable.clone().into(), "7".into())]);
    let source = if alias {
        source.alias(&variable, &path)
    } else {
        source
    };
    (source, variable)
}

#[test]
fn path_at_64_segments_keeps_value_and_provenance() {
    for alias in [false, true] {
        let (source, variable) = source(alias, 64);
        let resolved = Layers::new().push(source).resolve().unwrap();
        let mut value = &resolved.value;
        for _ in 0..64 {
            value = value.get("a").unwrap();
        }
        assert_eq!(value, &serde_json::json!(7));
        let rows = resolved.rows();
        assert_eq!(rows.len(), 1);
        let row = rows.first().unwrap();
        assert_eq!(row.path, vec!["a"; 64]);
        assert_eq!(row.source.name, variable);
    }
}

#[test]
fn path_at_65_segments_is_an_override_error_naming_the_variable() {
    for alias in [false, true] {
        let (source, variable) = source(alias, 65);
        let error = Layers::new().push(source).resolve().unwrap_err();
        assert_eq!(error.code().wire(), "CFG.OVERRIDE");
        assert!(error.code().hint().contains("64"));
        match sc_config::ConfigError::of(&error).unwrap() {
            ConfigError::Override { variable: actual } => assert_eq!(actual, variable),
            other => panic!("expected Override, got {other}"),
        }
    }
}
