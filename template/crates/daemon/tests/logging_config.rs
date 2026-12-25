//! The generated daemon owns the logging configuration at its public boundary.

#[test]
fn logging_config_accepts_logsettings_json() {
    let mut config: serde_json::Value =
        serde_json::from_str(include_str!("../../../config/default.json")).expect("default config");
    config["logging"] = serde_json::json!({
        "level": "Info", "logRoot": "/logs", "enableFileSink": true, "enableConsoleSink": false
    });
    let parsed: {{project-name | replace: "-", "_"}}_daemon::AppConfig = serde_json::from_value(config.clone()).expect("logging config");
    assert_eq!(
        parsed.logging.level,
        Some(sc_observability_types::LevelFilter::Info)
    );
    assert_eq!(
        parsed.logging.log_root.as_deref(),
        Some(std::path::Path::new("/logs"))
    );
    assert_eq!(parsed.logging.enable_file_sink, Some(true));
    assert_eq!(parsed.logging.enable_console_sink, Some(false));
    config["logging"]["retainedLogPolicy"] = serde_json::json!({});
    assert!(serde_json::from_value::<{{project-name | replace: "-", "_"}}_daemon::AppConfig>(config).is_err());
}
