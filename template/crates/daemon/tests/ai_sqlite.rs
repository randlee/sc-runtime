#[cfg(feature = "ai")]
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
    daemon::extensions::extend(&mut ops, &doctors, &stores, &directory, &matches, tokio_util::sync::CancellationToken::new(), &daemon::extensions())
        .await.expect("AI composition");
    let findings = doctors.run(sc_command::DoctorRequest { skip: vec!["ai".into()] }).await;
    assert!(findings.iter().any(|finding| finding.message == "1 AI profiles configured"));
    assert!(findings.iter().any(|finding| finding.message == "daemon configuration resolves"));
}

#[cfg(feature = "ai")]
#[tokio::test]
async fn permission_override_reaches_new_and_resumed_adapter_bindings() {
    use futures_util::StreamExt;
    let _guard = hexide_testing::HangGuard::new();
    for override_mode in [Some("ask"), None] {
        let root = tempfile::tempdir().unwrap();
        let stores = service::Stores::open(root.path().join("app.db")).await.unwrap();
        let fixture = sc_ai::FixtureAdapter::new(vec![sc_ai::BackendEvent::Finished(sc_ai::RunOutcome::Completed)]);
        let registry = || sc_ai::AdapterRegistry::new().with(sc_ai::BackendName::new("fixture"), std::sync::Arc::new(fixture.clone()));
        let config = serde_json::json!({"profiles": {
            "local": {"backend": "fixture", "permission": "auto"},
            "other": {"backend": "fixture"}
        }});
        let overrides = || daemon::ai::ProfileOverrides {
            permission: override_mode.map(|mode| format!("local={mode}")).into_iter().collect(),
            ..Default::default()
        };
        let (ai, _) = daemon::ai::compose_with(&stores, &config, overrides(), registry()).await.unwrap();
        let mut sessions = Vec::new();
        for name in ["local", "other"] {
            let session = ai.create(sc_ai::CreateRequest { request_id: sc_ai::RequestId::new(format!("create-{name}")), profile: name.into(), title: None }).await.unwrap();
            let response = ai.send(sc_ai::SendRequest { request_id: sc_ai::RequestId::new(format!("send-{name}")), session_id: session.session_id, text: "first".into() }).await.unwrap();
            let events = ai.event_stream(session.session_id, response.accepted_seq, tokio_util::sync::CancellationToken::new());
            futures_util::pin_mut!(events);
            loop {
                let event = events.next().await.expect("committed terminal event").unwrap();
                if matches!(event.payload, sc_ai::EventPayload::RunFinished { .. }) { break; }
            }
            sessions.push(session.session_id);
        }
        let expected = if override_mode.is_some() { sc_ai::PermissionMode::Ask } else { sc_ai::PermissionMode::Auto };
        assert_eq!(fixture.bindings()[0].profile.permission, expected);
        assert_eq!(fixture.bindings()[1].profile.permission, sc_ai::PermissionMode::Ask);
        drop(ai);
        let (resumed, _) = daemon::ai::compose_with(&stores, &config, overrides(), registry()).await.unwrap();
        let response = resumed.send(sc_ai::SendRequest { request_id: sc_ai::RequestId::new("resumed-send"), session_id: sessions[0], text: "resumed".into() }).await.unwrap();
        let events = resumed.event_stream(sessions[0], response.accepted_seq, tokio_util::sync::CancellationToken::new());
        futures_util::pin_mut!(events);
        loop {
            let event = events.next().await.expect("committed terminal event").unwrap();
            if matches!(event.payload, sc_ai::EventPayload::RunFinished { .. }) { break; }
        }
        let bindings = fixture.bindings();
        assert_eq!(bindings.len(), 3);
        assert_eq!(bindings[2].session_id, sessions[0]);
        assert_eq!(bindings[2].profile.permission, expected);
    }
}

#[cfg(feature = "ai")]
#[tokio::test]
async fn claude_and_pi_profile_count_honours_doctor_skip() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("config");
    std::fs::create_dir_all(&directory).unwrap();
    let mut config: serde_json::Value = serde_json::from_str(include_str!("../../../config/default.json")).unwrap();
    config["ai"]["profiles"] = serde_json::json!({
        "claude": {"backend": "claude", "workspace": root.path()},
        "pi": {"backend": "pi", "workspace": root.path()}
    });
    std::fs::write(directory.join("default.json"), serde_json::to_vec(&config).unwrap()).unwrap();
    let stores = service::Stores::open(root.path().join("app.db")).await.unwrap();
    let doctors = sc_command::Doctors::default();
    let mut ops = sc_command::Ops::<daemon::Server>::new();
    let matches = daemon::extension_args(clap::Command::new("test")).try_get_matches_from(["test"]).unwrap();
    daemon::extensions::extend(&mut ops, &doctors, &stores, &directory, &matches, tokio_util::sync::CancellationToken::new(), &daemon::extensions()).await.unwrap();
    let findings = doctors.run(sc_command::DoctorRequest { skip: vec!["ai".into()] }).await;
    assert!(findings.iter().any(|finding| finding.message == "2 AI profiles configured"));
    let skipped = doctors.run(sc_command::DoctorRequest { skip: vec!["ai".into(), "ai.profiles_configured".into()] }).await;
    assert!(!skipped.iter().any(|finding| finding.message.contains("AI profiles configured")));
}
