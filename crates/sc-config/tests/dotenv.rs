use super::support::{TempDir, environment, write_file};
use hexide_testing::{child, declared_env, output_guarded};
use sc_config::{ConfigError, DotEnvSource, Layers};
use serde_json::json;

#[test]
fn missing_and_empty_files_have_no_pairs() {
    let dir = TempDir::new();
    for present in [false, true] {
        if present {
            write_file(dir.path(), ".env", "");
        }
        let capture = || DotEnvSource::new(dir.path()).unwrap();
        assert!(capture().into_pairs().is_empty());
        let result = Layers::new().push(capture()).resolve().unwrap();
        assert_eq!(
            result.files(),
            if present {
                vec![dir.path().join(".env")]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn captured_layer_uses_env_rules_and_retains_its_path() {
    let dir = TempDir::new();
    write_file(
        dir.path(),
        ".env",
        "export APP_PORT=123\nAPP_TEXT=\"hello world\" # note\nOTHER=no\n",
    );
    let layer = DotEnvSource::new(dir.path()).unwrap().with_prefix("APP_");
    write_file(dir.path(), ".env", "APP_PORT=456");
    let result = Layers::new().push(layer).resolve().unwrap();
    assert_eq!(result.value, json!({"port":123,"text":"hello world"}));
    assert_eq!(result.files(), &[dir.path().join(".env")]);
    assert_eq!(result.rows()[0].source.name, "APP_PORT");
}

#[test]
fn substitution_is_file_local() {
    let dir = TempDir::new();
    write_file(
        dir.path(),
        ".env",
        r#"BASE_KEY="from file"
X="${BASE_KEY}/$LATER/$AMBIENT"
LATER=late
Y='$BASE_KEY'
Z=\$BASE_KEY
BASE_KEY=updated
FINAL=$BASE_KEY
"#,
    );
    let mut env = declared_env(&["SYSTEMROOT", "SystemRoot", "WINDIR"]);
    env.insert("BASE_KEY".into(), "outside".into());
    env.insert("AMBIENT".into(), "outside".into());
    env.insert("SC_CONFIG_DOTENV_TEST_CHILD".into(), "1".into());
    let mut cmd = child(std::env::current_exe().unwrap().to_str().unwrap(), &env);
    cmd.current_dir(dir.path()).args([
        "--exact",
        "test_config::dotenv::substitution_child",
        "--nocapture",
    ]);
    let output = output_guarded(cmd, &dir.path());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("checked substitution"));
}

#[test]
fn substitution_child() {
    if std::env::var_os("SC_CONFIG_DOTENV_TEST_CHILD").is_none() {
        return;
    }
    let before = std::env::vars_os().collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        DotEnvSource::new(".").unwrap().into_pairs(),
        environment(&[
            ("BASE_KEY", "from file"),
            ("X", "from file//"),
            ("LATER", "late"),
            ("Y", "$BASE_KEY"),
            ("Z", "$BASE_KEY"),
            ("BASE_KEY", "updated"),
            ("FINAL", "updated")
        ])
    );
    assert_eq!(
        std::env::vars_os().collect::<std::collections::BTreeMap<_, _>>(),
        before
    );
    println!("checked substitution");
}

fn check_secret(error: &sc_error::Error) {
    for output in [
        error.to_string(),
        format!("{error:?}"),
        format!("{:?}", error.fields()),
    ] {
        assert!(!output.contains("SENSITIVE"));
    }
}

#[test]
fn errors_identify_the_assignment_without_disclosing_content() {
    let dir = TempDir::new();
    for bad in ["B=SENSITIVE_2 more", "B=\"SENSITIVE_3", "B=${SENSITIVE_4"] {
        write_file(
            dir.path(),
            ".env",
            format!("# header\n\nA=\"SENSITIVE_1\ncontinued\"\n{bad}"),
        );
        let error = DotEnvSource::new(dir.path()).unwrap_err();
        check_secret(&error);
        assert!(
            matches!(ConfigError::of(&error), Some(ConfigError::Parse {path,line: 5,..})
            if path == dir.path().join(".env").to_string_lossy())
        );
    }
}

#[test]
fn directory_and_invalid_utf8_are_read_failures() {
    for directory in [true, false] {
        let dir = TempDir::new();
        let file = dir.path().join(".env");
        if directory {
            std::fs::create_dir(&file).unwrap();
        } else {
            write_file(dir.path(), ".env", b"A=SENSITIVE\xff");
        }
        let error = DotEnvSource::new(dir.path()).unwrap_err();
        check_secret(&error);
        assert!(
            matches!(ConfigError::of(&error), Some(ConfigError::Read {path,..})
            if path == file.to_string_lossy())
        );
    }
}
