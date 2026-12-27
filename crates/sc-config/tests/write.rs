use super::support::TempDir;
use sc_config::{ConfigError, write_file};
#[cfg(any(feature = "yaml", feature = "toml"))]
use sc_config::{FileSource, Layers};
use serde_json::{Value, json};

#[test]
fn unknown_extensions_write_json() {
    let dir = TempDir::new();
    for name in ["settings", "settings.conf"] {
        let path = dir.path().join(name);
        let value = json!({"z": 1, "a": {"c": 2, "b": 3}});
        write_file(&path, &value).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap(),
            value
        );
    }
}

#[cfg(all(feature = "yaml", feature = "toml"))]
#[test]
fn formats_round_trip_and_keep_nested_key_order() {
    let dir = TempDir::new();
    let value: Value = serde_json::from_str(r#"{"b":1,"a":{"z":2,"x":3},"c":4}"#).unwrap();
    for name in [
        "settings.json",
        "settings.yaml",
        "settings.yml",
        "settings.toml",
    ] {
        let path = dir.path().join(name);
        write_file(&path, &value).unwrap();
        let loaded: Value = Layers::new().push(FileSource::new(&path)).load().unwrap();
        assert_eq!(loaded, value, "{name}");
        assert_eq!(
            loaded
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["b", "a", "c"],
            "{name}"
        );
        assert_eq!(
            loaded["a"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["z", "x"],
            "{name}"
        );
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
}

#[cfg(feature = "toml")]
#[test]
fn toml_round_trips_quoted_keys_and_inline_tables() {
    let dir = TempDir::new();
    let path = dir.path().join("quoted.toml");
    let value = json!({"a.b": {"line\nbreak": 1}, "quote\"key": "value"});
    write_file(&path, &value).unwrap();
    let loaded: Value = Layers::new().push(FileSource::new(&path)).load().unwrap();
    assert_eq!(loaded, value);
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_read_write_keeps_source_order() {
    let dir = TempDir::new();
    let path = dir.path().join("source.yaml");
    std::fs::write(&path, "z: 1\ny: 2\nx: 3\n").unwrap();
    let value: Value = Layers::new().push(FileSource::new(&path)).load().unwrap();
    write_file(&path, &value).unwrap();
    let loaded: Value = Layers::new().push(FileSource::new(&path)).load().unwrap();
    let keys = loaded
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>();
    assert_eq!(keys, ["z", "y", "x"]);
}

#[cfg(feature = "toml")]
#[test]
fn toml_rejects_null_and_nonobject_without_touching_files() {
    let dir = TempDir::new();
    let path = dir.path().join("existing.toml");
    std::fs::write(&path, "original").unwrap();
    for value in [json!({"x": null}), json!({"x": [1, null]}), json!([1])] {
        let error = write_file(&path, &value).unwrap_err();
        assert!(matches!(
            sc_config::ConfigError::of(&error).unwrap(),
            ConfigError::Write { .. }
        ));
        assert_eq!(error.code().wire(), "CFG.WRITE");
        assert!(error.to_string().contains("existing.toml"));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let absent = dir.path().join("absent.toml");
        assert!(matches!(
            ConfigError::of(&write_file(&absent, &value).unwrap_err()),
            Some(ConfigError::Write { .. })
        ));
        assert!(!absent.exists());
    }
}

#[cfg(not(feature = "yaml"))]
#[test]
fn disabled_yaml_returns_unsupported_format() {
    let dir = TempDir::new();
    let path = dir.path().join("settings.yaml");
    assert!(matches!(
        ConfigError::of(&write_file(&path, &json!({})).unwrap_err()),
        Some(ConfigError::UnsupportedFormat {
            feature: "yaml",
            ..
        })
    ));
    assert!(!path.exists());
}

#[cfg(not(feature = "toml"))]
#[test]
fn disabled_toml_returns_unsupported_format() {
    let dir = TempDir::new();
    let path = dir.path().join("settings.toml");
    assert!(matches!(
        ConfigError::of(&write_file(&path, &json!({})).unwrap_err()),
        Some(ConfigError::UnsupportedFormat {
            feature: "toml",
            ..
        })
    ));
    assert!(!path.exists());
}

#[test]
fn failed_rename_or_missing_parent_returns_write_and_cleans_temp() {
    let dir = TempDir::new();
    let destination = dir.path().join("folder.json");
    std::fs::create_dir(&destination).unwrap();
    let error = write_file(&destination, &json!({"value": 1})).unwrap_err();
    assert_eq!(error.code().wire(), "CFG.WRITE");
    assert!(destination.is_dir());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    let absent = dir.path().join("missing/file.json");
    let error = write_file(&absent, &json!({})).unwrap_err();
    assert_eq!(error.code().wire(), "CFG.WRITE");
    assert!(error.to_string().contains("file.json"));
    assert!(!absent.exists());
}

#[cfg(unix)]
#[test]
fn replacement_preserves_setuid_permission_bit() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let path = dir.path().join("setuid.json");
    std::fs::write(&path, "original").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o4755)).unwrap();
    write_file(&path, &json!({"value": 1})).unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
        0o4755
    );
}

#[cfg(unix)]
#[test]
fn replacement_preserves_existing_permission_bits() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let path = dir.path().join("private.json");
    std::fs::write(&path, "original").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    write_file(&path, &json!({"updated": true})).unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
        0o600
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
        json!({"updated": true})
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn replacement_follows_symlink_and_retains_link() {
    let dir = TempDir::new();
    let target_dir = dir.path().join("target");
    std::fs::create_dir(&target_dir).unwrap();
    let target = target_dir.join("data.json");
    std::fs::write(&target, "original").unwrap();
    let link = dir.path().join("settings.json");
    let link_target = std::path::Path::new("target").join("data.json");
    std::os::unix::fs::symlink(&link_target, &link).unwrap();
    write_file(&link, &json!({"updated": true})).unwrap();
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read_link(&link).unwrap(), link_target);
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&target).unwrap()).unwrap(),
        json!({"updated": true})
    );
    assert_eq!(std::fs::read_dir(&target_dir).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn replacement_follows_dangling_symlink_to_new_target() {
    let dir = TempDir::new();
    let target = dir.path().join("new.json");
    let link = dir.path().join("settings.json");
    std::os::unix::fs::symlink("new.json", &link).unwrap();
    write_file(&link, &json!({"created": true})).unwrap();
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&target).unwrap()).unwrap(),
        json!({"created": true})
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}
