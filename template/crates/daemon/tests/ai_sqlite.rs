use {{project-name | replace: "-", "_"}}_daemon as daemon;

#[tokio::test]
async fn extension_registers_profile_count_and_actual_config_directory() {
    let root = tempfile::tempdir().expect("project directory");
    let directory = root.path().join("custom-config");
    std::fs::create_dir_all(&directory).expect("config directory");
    let mut config: serde_json::Value = serde_json::from_str(include_str!("../../../config/default.json"))
        .expect("default config");
    config["ai"]["profiles"] = serde_json::json!({"local":{"backend":"codex","launch":{}}});
    std::fs::write(directory.join("default.json"), serde_json::to_vec(&config).expect("config JSON"))
        .expect("config file");
    let stores = service::Stores::open(root.path().join("app.db")).await.expect("stores");
    let doctors = sc_command::Doctors::default();
    let mut ops = sc_command::Ops::<daemon::Server>::new();
    let matches = daemon::extension_args(clap::Command::new("test"))
        .try_get_matches_from(["test"]).expect("extension arguments");
    daemon::extensions::extend(&mut ops, &doctors, &stores, &directory, &matches, tokio_util::sync::CancellationToken::new())
        .await.expect("AI composition");
    let findings = doctors.run(sc_command::DoctorRequest { skip: vec!["ai".into()] }).await;
    assert!(findings.iter().any(|finding| finding.message == "1 AI profiles configured"));
    assert!(findings.iter().any(|finding| finding.message == "daemon configuration resolves"));
}
