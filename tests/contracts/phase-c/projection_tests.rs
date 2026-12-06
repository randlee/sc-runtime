//! C3-only generic projection proof; installed only into a generated test venue.
#[path = "../../../tests/support/executor_double.rs"]
mod executor;
use executor::RecordingExecutor;
use sc_command::{Envelope, ErrorKind, OpError};
use sc_cron_commands::{
    CronExecutor, CronOperation, CronRequest, CronResponse, EndResult, ListResult, ScheduleState,
    ScheduleView, TargetKind,
};
use serde_json::{Value, json};
use std::{
    ops::Deref,
    sync::Arc,
    time::{Duration, Instant},
};

fn requests() -> Vec<CronRequest> {
    let mut values = vec![
        json!({"version":"1","command":"cron.end","request":{"name":"nightly","generation":3,"reason":"operator stopped"}}),
        json!({"version":"1","command":"cron.list","request":{"state":"all","limit":100,"cursor":null}}),
    ];
    for target in [
        json!({"kind":"rust"}),
        json!({"kind":"python","module":"/configured/nightly.py"}),
        json!({"kind":"monty","source":"result=1"}),
    ] {
        values.push(json!({"version":"1","command":"cron.start","request":{"name":"nightly","cron":"0 * * * *","timeout_ms":25000,"target":target,"payload":{},"environment":{"dotenv":[],"variables":{}}}}));
    }
    values
        .into_iter()
        .map(|body| serde_json::from_value(body).expect("canonical input"))
        .collect()
}

fn reply(request: &CronRequest) -> Envelope<CronResponse> {
    let response = match &request.operation {
        CronOperation::Start(start) => CronResponse::Started(ScheduleView {
            id: 7,
            generation: 3,
            name: start.name.clone(),
            cron: start.cron.clone(),
            target: match start.target {
                sc_cron_commands::ExecutionTarget::Rust => TargetKind::Rust,
                sc_cron_commands::ExecutionTarget::Python { .. } => TargetKind::Python,
                sc_cron_commands::ExecutionTarget::Monty { .. } => TargetKind::Monty,
            },
            enabled: true,
            state: ScheduleState::Active,
            next_run_ms: Some(1),
        }),
        CronOperation::End(_) => CronResponse::Ended(EndResult {
            id: 7,
            generation: 3,
        }),
        CronOperation::List(_) => CronResponse::Listed(ListResult {
            items: vec![],
            next_cursor: None,
        }),
    };
    Envelope::success(response)
}

fn verb(request: &CronRequest) -> &'static str {
    match request.operation {
        CronOperation::Start(_) => "start",
        CronOperation::End(_) => "end",
        CronOperation::List(_) => "list",
    }
}

struct ProjectionFixture {
    daemon: sc_runtime::testing::DaemonFixture,
    _database: tempfile::TempDir,
}

impl Deref for ProjectionFixture {
    type Target = sc_runtime::testing::DaemonFixture;

    fn deref(&self) -> &Self::Target {
        &self.daemon
    }
}

impl ProjectionFixture {
    async fn shutdown(self) -> Result<(), sc_runtime::RuntimeError> {
        self.daemon.shutdown().await
    }
}

async fn fixture(executor: Arc<RecordingExecutor>) -> ProjectionFixture {
    let mut config = sc_runtime::DaemonConfig::default();
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let http: Arc<dyn CronExecutor> = executor.clone();
    let mcp: Arc<dyn CronExecutor> = executor;
    let app = sc_transport::AppName::new("cron-projection-probe").expect("name");
    let database = tempfile::tempdir().expect("SQLite directory");
    let database_path = database.path().join("widgets.db");
    let daemon = sc_runtime::testing::DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&app, &config)
            .stores(move || async move {
                Ok(service::Stores::open(database_path)
                    .await
                    .expect("SQLite stores"))
            })
            .routes(move |_| daemon::cron_commands::router(http))
            .mcp(move |stores| daemon::mcp::service_with_cron_executor(stores, mcp)),
        || async {},
    )
    .await
    .expect("generic fixture");
    ProjectionFixture {
        daemon,
        _database: database,
    }
}

async fn mcp(fixture: &sc_runtime::testing::DaemonFixture, method: &str, params: Value) -> Value {
    let url = format!(
        "http://{}/mcp",
        fixture.endpoint_str().strip_prefix("tcp:").expect("tcp")
    );
    reqwest::Client::new()
        .post(url)
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
        .send()
        .await
        .expect("MCP response")
        .json::<Value>()
        .await
        .expect("MCP JSON")
}

#[tokio::test]
async fn all_three_ui_projections_forward_same_requests_results_and_deadlines() {
    let executor = Arc::new(RecordingExecutor::default());
    let fixture = fixture(executor.clone()).await;
    for request in requests() {
        let body = serde_json::to_value(&request).expect("wire");
        let expected = reply(&request);
        let expected_json = serde_json::to_value(&expected).expect("response");
        for transport in ["http", "mcp", "cli"] {
            executor
                .replies
                .lock()
                .expect("queue")
                .push_back(expected.clone());
            let before = Instant::now();
            let received = match transport {
                "http" => fixture
                    .client()
                    .post::<Value, _>(&format!("/ops/cron.{}", verb(&request)), &body)
                    .await
                    .expect("HTTP envelope"),
                "mcp" => mcp(
                    &fixture,
                    "tools/call",
                    json!({"name":format!("cron.{}",verb(&request)),"arguments":body}),
                )
                .await["result"]["structuredContent"]
                    .clone(),
                _ => {
                    let command = cli::parse(&[
                        "cron".into(),
                        verb(&request).into(),
                        "--request".into(),
                        body.to_string(),
                        "--json".into(),
                        "--endpoint".into(),
                        fixture.endpoint_str(),
                    ])
                    .expect("CLI parse");
                    let (status, text) = cli::execute(command).await;
                    assert_eq!(status, std::process::ExitCode::SUCCESS);
                    serde_json::from_str(&text).expect("CLI envelope")
                }
            };
            assert_eq!(received, expected_json, "{transport}");
            let after = Instant::now();
            let (observed, deadline) = executor
                .calls
                .lock()
                .expect("calls")
                .pop()
                .expect("one executor call");
            assert_eq!(observed, request);
            assert!(
                deadline >= before + Duration::from_secs(30)
                    && deadline <= after + Duration::from_secs(30)
            );
            assert!(
                executor.calls.lock().expect("calls").is_empty(),
                "exactly one call"
            );
        }
    }
    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn actual_tool_and_openapi_schemas_use_versioned_typed_contract() {
    let executor = Arc::new(RecordingExecutor::default());
    let fixture = fixture(executor).await;
    let tools = mcp(&fixture, "tools/list", json!({})).await;
    let tools = tools["result"]["tools"]
        .as_array()
        .expect("actual tools list");
    for name in ["cron.start", "cron.end", "cron.list"] {
        let tool = tools
            .iter()
            .find(|tool| tool["name"] == name)
            .expect("standard verb");
        let variants = tool["inputSchema"]["oneOf"]
            .as_array()
            .expect("same canonical request union");
        assert_eq!(variants.len(), 3);
        for variant in variants {
            assert_eq!(variant["additionalProperties"], false);
            assert_eq!(variant["properties"]["version"]["enum"], json!(["1"]));
            assert_eq!(
                variant["required"],
                json!(["version", "command", "request"])
            );
        }
    }
    let spec: Value = fixture
        .client()
        .get("/openapi.json")
        .await
        .expect("OpenAPI");
    let components = &spec["components"]["schemas"];
    for verb in ["start", "end", "list"] {
        let operation = &spec["paths"][format!("/ops/cron.{verb}")]["post"];
        assert_eq!(
            operation["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/CronRequest"
        );
        let reference =
            operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
                .as_str()
                .expect("typed envelope ref");
        let name = reference
            .strip_prefix("#/components/schemas/")
            .expect("component");
        assert!(
            components[name]["oneOf"].is_array(),
            "canonical success/failure alternatives"
        );
        assert!(
            components[name]["oneOf"][0]["properties"]["data"]["oneOf"].is_array(),
            "typed CronResponse union"
        );
    }
    assert_eq!(
        components["CronRequest"]["oneOf"]
            .as_array()
            .expect("typed request")
            .len(),
        3
    );
    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn application_override_errors_survive_all_ui_wrappers() {
    let executor = Arc::new(RecordingExecutor::default());
    let fixture = fixture(executor.clone()).await;
    let request = requests().remove(0);
    let body = serde_json::to_value(&request).expect("wire");
    let error: Envelope<CronResponse> = Envelope::failure(
        OpError::from_code(
            ErrorKind::Conflict,
            "APP.CRON.CONFLICT",
            "application-owned refusal",
        )
        .with_suggestion("follow application policy"),
    );
    let expected = serde_json::to_value(&error).expect("error wire");
    executor
        .replies
        .lock()
        .expect("queue")
        .push_back(error.clone());
    let received: Value = fixture
        .client()
        .post("/ops/cron.end", &body)
        .await
        .expect("HTTP error envelope");
    assert_eq!(received, expected);
    executor
        .replies
        .lock()
        .expect("queue")
        .push_back(error.clone());
    let received = mcp(
        &fixture,
        "tools/call",
        json!({"name":"cron.end","arguments":body}),
    )
    .await;
    assert_eq!(received["result"]["structuredContent"], expected);
    assert_eq!(received["result"]["isError"], true);
    executor.replies.lock().expect("queue").push_back(error);
    let command = cli::parse(&[
        "cron".into(),
        "end".into(),
        "--request".into(),
        body.to_string(),
        "--json".into(),
        "--endpoint".into(),
        fixture.endpoint_str(),
    ])
    .expect("CLI parse");
    let (status, text) = cli::execute(command).await;
    assert_ne!(status, std::process::ExitCode::SUCCESS);
    assert_eq!(
        serde_json::from_str::<Value>(&text).expect("CLI error envelope"),
        expected
    );
    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn malformed_or_mismatched_requests_never_reach_executor() {
    let executor = Arc::new(RecordingExecutor::default());
    let fixture = fixture(executor.clone()).await;
    let request = serde_json::to_value(requests().remove(0)).expect("end wire");
    let result: Value = fixture
        .client()
        .post("/ops/cron.start", &request)
        .await
        .expect("canonical rejection");
    assert_eq!(result["error"]["kind"], "invalid_input");
    assert!(
        cli::parse(&[
            "cron".into(),
            "start".into(),
            "--request".into(),
            request.to_string()
        ])
        .is_err()
    );
    let unknown = json!({"version":"1","command":"cron.list","request":{"state":"all","limit":1,"cursor":null,"unknown":true}});
    let result: Value = fixture
        .client()
        .post("/ops/cron.list", &unknown)
        .await
        .expect("strict rejection");
    assert_eq!(result["error"]["kind"], "invalid_input");
    assert!(executor.calls.lock().expect("calls").is_empty());
    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn shared_projection_forwards_exact_application_deadline_without_restarting_it() {
    let executor = RecordingExecutor::default();
    let request = requests().remove(0);
    executor
        .replies
        .lock()
        .expect("queue")
        .push_back(reply(&request));
    let deadline = Instant::now() + Duration::from_millis(123);
    service::cron_commands::execute(&executor, "cron.end", request.clone(), deadline).await;
    let calls = executor.calls.lock().expect("calls");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0], (request, deadline));
}

#[tokio::test]
async fn duplicate_mcp_fields_are_rejected_before_execution() {
    let executor = Arc::new(RecordingExecutor::default());
    executor
        .replies
        .lock()
        .expect("queue")
        .push_back(Envelope::success(CronResponse::Listed(ListResult {
            items: vec![],
            next_cursor: None,
        })));
    let fixture = fixture(executor.clone()).await;
    let url = format!(
        "http://{}/mcp",
        fixture.endpoint_str().strip_prefix("tcp:").expect("tcp")
    );
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"cron.list","arguments":{"version":"1","command":"cron.list","request":{"state":"all","limit":1,"limit":2,"cursor":null}}}}"#;
    let response = reqwest::Client::new()
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(raw)
        .send()
        .await
        .expect("MCP")
        .json::<Value>()
        .await
        .expect("JSON");
    fixture.shutdown().await.expect("shutdown");
    assert!(
        executor.calls.lock().expect("calls").is_empty(),
        "duplicate fields must not reach executor"
    );
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(response["result"]["structuredContent"]["error"]["code"],
        "CRON.COMMAND.INVALID_INPUT", "canonical DTO rejection survives the MCP wrapper");
}


#[tokio::test]
async fn opaque_payload_duplicate_keys_have_identical_cli_http_mcp_semantics() {
    let raw = r#"{"version":"1","command":"cron.start","request":{"name":"nightly","cron":"0 * * * *","timeout_ms":25000,"target":{"kind":"rust"},"payload":{"x":1,"x":2},"environment":{"dotenv":[],"variables":{}}}}"#;
    let expected: CronRequest = serde_json::from_str(raw).expect("sole canonical parser accepts opaque payload");
    let executor = Arc::new(RecordingExecutor::default());
    let fixture = fixture(executor.clone()).await;
    let endpoint = fixture.endpoint_str();
    let base = format!("http://{}", endpoint.strip_prefix("tcp:").expect("tcp"));
    let client = reqwest::Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
    for ui in ["http", "mcp", "cli"] {
        executor.replies.lock().unwrap().push_back(reply(&expected));
        let result = match ui {
            "http" => client.post(format!("{base}/ops/cron.start")).header("content-type", "application/json")
                .body(raw).send().await.unwrap().json::<Value>().await.unwrap(),
            "mcp" => {
                let call = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"cron.start","arguments":{raw}}}}}"#);
                client.post(format!("{base}/mcp")).header("content-type", "application/json")
                    .header("accept", "application/json, text/event-stream").body(call)
                    .send().await.unwrap().json::<Value>().await.unwrap()["result"]["structuredContent"].clone()
            }
            _ => {
                let command = cli::parse(&["cron".into(),"start".into(),"--request".into(),raw.into(),
                    "--json".into(),"--endpoint".into(),endpoint.clone()]).unwrap();
                let (status,text)=cli::execute(command).await;
                assert_eq!(status,std::process::ExitCode::SUCCESS);
                serde_json::from_str(&text).unwrap()
            }
        };
        assert_eq!(result,serde_json::to_value(reply(&expected)).unwrap(),"{ui}");
        let (seen,_)=executor.calls.lock().unwrap().pop().expect("one canonical dispatch");
        assert_eq!(seen,expected,"{ui}");
        assert!(executor.calls.lock().unwrap().is_empty());
    }
    fixture.shutdown().await.unwrap();
}

#[test]
fn cli_debug_does_not_render_raw_cron_request_values() {
    let request=r#"{"version":"1","command":"cron.list","request":{"state":"all","limit":1,"cursor":null}}"#;
    let canary="CONFIDENTIAL_RAW_REQUEST";
    let command=cli::parse(&["cron".into(),"start".into(),"--request".into(),canary.into()]);
    // Invalid JSON remains a usage error whose Debug cannot retain raw input.
    assert!(!format!("{command:?}").contains(canary));
    let valid=cli::parse(&["cron".into(),"list".into(),"--request".into(),request.into()]).unwrap();
    assert!(!format!("{valid:?}").contains(request));
}

#[test]
fn successful_cli_cron_debug_redacts_each_sensitive_value_without_changing_request() {
    let targets = [
        serde_json::json!({"kind":"rust"}),
        serde_json::json!({"kind":"python", "module":"CONFIDENTIAL_PYTHON_MODULE"}),
        serde_json::json!({"kind":"monty", "source":"CONFIDENTIAL_MONTY_SOURCE"}),
    ];
    for target in targets {
        let request = serde_json::json!({
            "version":"1", "command":"cron.start", "request":{
                "name":"CONFIDENTIAL_SCHEDULE_NAME", "cron":"0 * * * *", "timeout_ms":25000,
                "target":target, "payload":{"token":"CONFIDENTIAL_PAYLOAD"},
                "environment":{
                    "dotenv":[{"path":"/CONFIDENTIAL_DOTENV_PATH", "required":true}],
                    "variables":{
                        "SECRET_VALUE":{"set":"CONFIDENTIAL_ENV_VALUE"},
                        "SECRET_REFERENCE":{"reference":"CONFIDENTIAL_ENV_REFERENCE"}
                    }
                }
            }
        });
        let command = cli::parse(&[
            "cron".into(),
            "start".into(),
            "--request".into(),
            request.to_string(),
            "--endpoint".into(),
            "tcp:CONFIDENTIAL_ENDPOINT".into(),
            "--json".into(),
        ])
        .expect("valid canonical cron.start");
        for diagnostic in [format!("{command:?}"), format!("{command:#?}")] {
            assert!(diagnostic.contains("Cron"));
            for canary in [
                "CONFIDENTIAL_SCHEDULE_NAME",
                "CONFIDENTIAL_PAYLOAD",
                "CONFIDENTIAL_PYTHON_MODULE",
                "CONFIDENTIAL_MONTY_SOURCE",
                "CONFIDENTIAL_DOTENV_PATH",
                "CONFIDENTIAL_ENV_VALUE",
                "CONFIDENTIAL_ENV_REFERENCE",
                "CONFIDENTIAL_ENDPOINT",
            ] {
                assert!(
                    !diagnostic.contains(canary),
                    "public Command Debug exposed {canary}"
                );
            }
        }
        match command {
            cli::Command::Cron {
                endpoint,
                json,
                request: parsed,
            } => {
                let parsed: CronRequest = serde_json::from_value(parsed)
                    .expect("validated CLI request");
                let expected: CronRequest =
                    serde_json::from_value(request).expect("canonical request");
                assert_eq!(
                    parsed, expected,
                    "diagnostic redaction must preserve dispatch data"
                );
                assert_eq!(endpoint.as_deref(), Some("tcp:CONFIDENTIAL_ENDPOINT"));
                assert!(json);
            }
            _ => panic!("expected parsed cron request"),
        }
    }
}
