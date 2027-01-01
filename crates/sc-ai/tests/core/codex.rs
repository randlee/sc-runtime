use super::*;

#[tokio::test]
async fn tool_output_is_persisted_with_public_ids_and_legacy_events_default_empty() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![
        BackendEvent::ToolStarted {
            tool_id: "private-native-id".into(),
            name: "commandExecution".into(),
            input: "echo safe".into(),
        },
        BackendEvent::ToolFinished {
            tool_id: "private-native-id".into(),
            ok: true,
            output: "safe output".into(),
        },
        BackendEvent::Finished(RunOutcome::Completed),
    ]);
    let ai = service(db, fixture).await;
    let id = create(&ai).await.session_id;
    ai.send(send(id, "tool", "run tool")).await.unwrap();
    wait(&ai, id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    let rows = events(&ai, id).await;
    assert!(rows.iter().any(|row| row.payload
        == EventPayload::ToolFinished {
            tool_id: 1,
            ok: true,
            output: "safe output".into(),
        }));
    let legacy: EventPayload = serde_json::from_value(serde_json::json!({
        "kind":"tool_finished", "data":{"tool_id":1,"ok":true}
    }))
    .unwrap();
    assert_eq!(
        legacy,
        EventPayload::ToolFinished {
            tool_id: 1,
            ok: true,
            output: String::new()
        }
    );
    assert!(
        !serde_json::to_string(&rows)
            .unwrap()
            .contains("private-native-id")
    );
}

struct ProbeEnv {
    fixture: FixtureAdapter,
    seen: Arc<Mutex<Vec<sc_invoke::Env>>>,
}
#[async_trait::async_trait]
impl AiAdapter for ProbeEnv {
    fn capabilities(&self) -> Capabilities {
        self.fixture.capabilities()
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        self.seen.lock().unwrap().push(env.clone());
        self.fixture.check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.fixture.open(binding).await
    }
}

#[tokio::test]
async fn create_and_doctor_receive_resolved_named_source_map_and_passthrough() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let mut configured = profile();
    configured.launch.env_source = Some(sc_invoke::EnvSourceName::new("fixture-source").unwrap());
    configured.launch.cwd = Some(std::env::current_dir().unwrap());
    configured.launch.env_passthrough = vec!["PATH".into()];
    configured.launch.env = sc_invoke::JobEnv::new(BTreeMap::from([(
        "JOB_SECRET".into(),
        "fixture-value".into(),
    )]));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let adapter = ProbeEnv {
        fixture: FixtureAdapter::default(),
        seen: seen.clone(),
    };
    let mut sources = sc_invoke::EnvSources::new();
    sources.register(Box::new(Source)).unwrap();
    let ai = Ai::new(
        db,
        BTreeMap::from([("local".into(), configured)]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sources,
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    create(&ai).await;
    let findings = Doctor::check(&ai).await;
    assert_eq!(findings[0].level, DoctorLevel::Ok);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    for env in seen.iter() {
        assert_eq!(env["JOB_SECRET"], "fixture-value");
        assert_eq!(env["SOURCE_SECRET"], "source-private-value");
        assert_eq!(env["PATH"], std::env::var("PATH").unwrap());
    }
}
