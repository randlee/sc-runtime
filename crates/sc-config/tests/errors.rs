use super::support;

use std::error::Error as _;

use sc_config::ConfigError;
use serde::Deserialize;
use support::{TempDir, load_value, write_file};

fn assert_error<E: std::error::Error>() {}

#[test]
fn config_error_implements_required_traits() {
    // REQ-CFG-0023
    fn assert_variant<T: std::fmt::Display + std::fmt::Debug>() {}
    assert_variant::<ConfigError<'_>>();
    assert_error::<sc_error::Error>();
}

#[test]
fn missing_default_carries_the_path() {
    let dir = TempDir::new();
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::MissingDefault { path } => {
            assert!(path.ends_with("default.json"));
            assert!(
                ConfigError::MissingDefault { path }
                    .to_string()
                    .contains("default.json")
            );
        }
        other => panic!("unexpected {other}"),
    }
}

#[test]
fn unreadable_default_and_local_are_read_errors() {
    let dir = TempDir::new();
    std::fs::create_dir(dir.path().join("default.json")).unwrap();
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    assert!(error.source().unwrap().is::<std::io::Error>());
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Read { path, .. } => {
            assert!(path.ends_with("default.json"));
            assert!(error.to_string().contains(&path.to_string()));
        }
        other => panic!("unexpected {other}"),
    }

    let dir = TempDir::new();
    write_file(dir.path(), "default.json", "{}");
    std::fs::create_dir(dir.path().join("local.json")).unwrap();
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Read { path, .. } => assert!(path.ends_with("local.json")),
        other => panic!("unexpected {other}"),
    }
}

/// Both Loader and FileSource reject character devices at configuration paths.
#[cfg(unix)]
#[test]
fn loader_and_file_source_refuse_a_character_device() {
    use sc_config::{FileSource, Layers};

    for name in ["default.json", "local.json"] {
        let dir = TempDir::new();
        write_file(dir.path(), "default.json", "{}");
        let path = dir.path().join(name);
        let _ = std::fs::remove_file(&path);
        std::os::unix::fs::symlink("/dev/null", &path).unwrap();

        let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
        assert_eq!(error.code().wire(), "CFG.READ", "{name}: {error}");
        match sc_config::ConfigError::of(&error).unwrap() {
            ConfigError::Read { path: reported, .. } => {
                assert_eq!(reported, path.to_string_lossy())
            }
            other => panic!("unexpected {other}"),
        }

        let error = Layers::new()
            .push(FileSource::new(&path))
            .load::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(error.code().wire(), "CFG.READ", "{name}: {error}");
    }
}

#[test]
fn invalid_json_reports_line_and_path() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.json", "{\"a\": 1,\n  \"b\": }");
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Parse { path, line, .. } => {
            assert!(path.ends_with("default.json"));
            assert_eq!(line, 2);
            let text = error.to_string();
            assert!(text.contains(&path.to_string()));
            assert!(text.contains("line 2"));
        }
        other => panic!("unexpected {other}"),
    }
}

#[test]
fn invalid_local_json_and_non_utf8_are_parse_errors() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.json", "{}");
    write_file(dir.path(), "local.json", "{");
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Parse { path, .. } => assert!(path.ends_with("local.json")),
        other => panic!("unexpected {other}"),
    }

    let dir = TempDir::new();
    write_file(dir.path(), "default.json", [0xff, 0xfe, 0x00]);
    let error = load_value(dir.path(), "my-app", &[]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Parse { path, .. } => assert!(path.ends_with("default.json")),
        other => panic!("unexpected {other}"),
    }
}

#[test]
fn failed_override_carries_the_variable_name() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.json", r#"{"a":1}"#);
    let error = load_value(dir.path(), "my-app", &[("MY_APP__A__B", "2")]).unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::Override { variable } => {
            assert_eq!(variable, "MY_APP__A__B");
            assert!(error.to_string().contains("MY_APP__A__B"));
        }
        other => panic!("unexpected {other}"),
    }
}

#[test]
fn type_mismatch_lists_files_and_variables() {
    #[derive(Debug, Deserialize)]
    struct Target {
        #[allow(dead_code)]
        port: u16,
        #[allow(dead_code)]
        name: String,
    }

    let dir = TempDir::new();
    write_file(dir.path(), "default.json", r#"{"port":"not-a-number"}"#);
    write_file(dir.path(), "local.json", "{}");
    let error = sc_config::Loader::new(
        sc_config::AppName::new("my-app").unwrap(),
        dir.path().to_path_buf(),
        support::environment(&[("MY_APP__NAME", "x")]),
    )
    .load::<Target>()
    .unwrap_err();
    // REQ-CFG-0004, REQ-CFG-0022 and REQ-RUN-0707
    assert!(matches!(
        ConfigError::of(&error),
        Some(ConfigError::Deserialize { .. })
    ));
    assert!(error.source().unwrap().is::<serde_json::Error>());
    let files = support::detail_list(&error, "files");
    let variables = support::detail_list(&error, "variables");
    assert!(files.iter().any(|path| path.ends_with("default.json")));
    assert!(files.iter().any(|path| path.ends_with("local.json")));
    assert!(variables.iter().any(|name| name == "MY_APP__NAME"));
    let text = error.to_string();
    assert_eq!(ConfigError::of(&error).unwrap().to_string(), text);
    assert!(text.contains("MY_APP__NAME"));
    assert!(files.iter().all(|path| text.contains(path)));
    assert!(!format!("{:?}", error.fields().details).contains("not-a-number"));
}

#[test]
fn stable_codes_match_the_inventory() {
    use sc_config::codes;
    for (code, wire) in [
        (codes::MISSING_DEFAULT, "CFG.MISSING_DEFAULT"),
        (codes::READ, "CFG.READ"),
        (codes::PARSE, "CFG.PARSE"),
        (codes::OVERRIDE, "CFG.OVERRIDE"),
        (codes::DESERIALIZE, "CFG.DESERIALIZE"),
        (codes::INVALID_NAME, "CONFIG.INVALID_NAME"),
    ] {
        assert_eq!(code.wire(), wire);
        assert!(!code.hint().is_empty());
    }
    assert!(
        codes::parse("default.json", 2, 4, "eof")
            .to_string()
            .contains("line 2")
    );
}

#[test]
fn malformed_input_returns_errors() {
    let empty = TempDir::new();
    write_file(empty.path(), "default.json", "");
    assert!(load_value(empty.path(), "my-app", &[]).is_err());

    let bytes = TempDir::new();
    write_file(bytes.path(), "default.json", [0xff, 0xfe, 0x00]);
    assert!(load_value(bytes.path(), "my-app", &[]).is_err());

    let truncated = TempDir::new();
    write_file(truncated.path(), "default.json", r#"{"a":"#);
    assert!(load_value(truncated.path(), "my-app", &[]).is_err());

    let missing = TempDir::new();
    let absent = missing.path().join("does-not-exist");
    let error = load_value(&absent, "my-app", &[]).unwrap_err();
    assert!(matches!(
        sc_config::ConfigError::of(&error).unwrap(),
        ConfigError::MissingDefault { .. }
    ));

    let array = TempDir::new();
    write_file(array.path(), "default.json", "[1,2]");
    let error = load_value(array.path(), "my-app", &[("MY_APP__A", "1")]).unwrap_err();
    assert!(matches!(
        sc_config::ConfigError::of(&error).unwrap(),
        ConfigError::Override { .. }
    ));
}
