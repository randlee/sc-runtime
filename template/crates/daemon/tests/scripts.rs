#![cfg(feature = "scripts")]

use hexide_testing::await_guarded;
use sc_command::{Ops, observability::CanonicalLog};
use sc_observability_types::{LogEvent, ServiceName, v2::EventError};
use sc_runtime::{DaemonConfig, testing::DaemonFixture};
use sc_script::monty::MontyRunner;
#[cfg(feature = "python")]
use sc_script::python::PythonRunner;
use serde_json::{Value, json};
use service::scripts::{AppObjects, Scripts};
#[cfg(feature = "python")]
use std::num::NonZeroUsize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use utoipa_axum::router::OpenApiRouter;

const EXAMPLES: &[(&str, u64)] = &[
    ("monty_example", 7),
    #[cfg(feature = "python")]
    ("python_example", 9),
];

#[cfg(feature = "mcp")]
type Server = {{project-name | replace: "-", "_"}}_daemon::mcp::WidgetServer;
#[cfg(not(feature = "mcp"))]
type Server = ();

struct Data {
    path: Option<PathBuf>,
    reader: Option<monty_invoke::AsyncHostFn>,
    rows: u64,
}
include!("script_layouts/{{db}}.rs");

struct Log {
    service: ServiceName,
    events: Mutex<Vec<LogEvent>>,
}
impl CanonicalLog for Log {
    fn service_name(&self) -> &ServiceName {
        &self.service
    }
    fn emit(&self, event: LogEvent) -> Result<(), EventError> {
        self.events.lock().unwrap().push(event);
        Ok(())
    }
}
fn objects(data: Data, directory: PathBuf) -> (AppObjects, Arc<Log>) {
    let logger = Arc::new(Log {
        service: ServiceName::new({{project-name | replace: "-", "_"}}_daemon::APP_NAME).unwrap(),
        events: Mutex::new(Vec::new()),
    });
    (
        AppObjects {
            cache: Arc::new(AtomicU64::new(7)),
            config: json!({"greeting":"hi", "python_threads":2}),
            directory,
            logger: logger.clone(),
            database: data.path,
            store_read: data.reader,
        },
        logger,
    )
}

#[derive(Clone)]
struct State {
    http: OpenApiRouter,
    #[cfg(feature = "mcp")]
    tools: rmcp::handler::server::router::tool::ToolRouter<Server>,
}
async fn serve(scripts: Arc<Scripts>, stopped: Arc<AtomicBool>) -> DaemonFixture {
    let mut ops = Ops::<Server>::new();
    let surfaces = if {{project-name | replace: "-", "_"}}_daemon::MCP_ENABLED {
        sc_command::Surfaces::ALL
    } else {
        sc_command::Surfaces::ALL.without_mcp()
    };
    {{project-name | replace: "-", "_"}}_daemon::scripts::register(&mut ops, surfaces, Some(scripts.clone()));
    let built = ops.build().unwrap();
    let state = State {
        http: built.http,
        #[cfg(feature = "mcp")]
        tools: built.tools,
    };
    let app = sc_transport::AppName::new({{project-name | replace: "-", "_"}}_daemon::APP_NAME).unwrap();
    let mut config = DaemonConfig::default();
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let builder = sc_runtime::Daemon::builder(&app, &config)
        .stores(move || async { Ok(state) })
        .routes(|state| state.http);
    #[cfg(feature = "mcp")]
    let builder = builder.mcp(|state| {
        use rmcp::transport::streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
        };
        StreamableHttpService::<Server, LocalSessionManager>::new(
            move || Ok(Server::new(state.tools.clone())),
            Arc::new(LocalSessionManager::default()),
            StreamableHttpServerConfig::default()
                .with_legacy_session_mode(false)
                .with_json_response(true),
        )
    });
    DaemonFixture::start_with(builder, move || async move {
        scripts.shutdown().await;
        stopped.store(true, Ordering::SeqCst);
    })
    .await
    .unwrap()
}

#[cfg(feature = "mcp")]
async fn rpc(fixture: &DaemonFixture, method: &str, params: Value) -> Value {
    let sc_transport::Endpoint::Tcp(address) = fixture.endpoint() else {
        panic!("TCP fixture");
    };
    reqwest::Client::new()
        .post(format!("http://{address}/mcp"))
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn scripts_follow_relocated_application_sources() {
    await_guarded(
        async {
            const PROBE: &str = "SC_TEMPLATE_RELOCATED_SCRIPT_PROBE";
            if std::env::var_os(PROBE).is_some() {
                let (app, _) = objects(
                    Data {
                        path: None,
                        reader: None,
                        rows: 0,
                    },
                    std::env::current_dir().unwrap().join("scripts"),
                );
                let scripts = Arc::new({{project-name | replace: "-", "_"}}_daemon::scripts::build(app).unwrap());
                let stopped = Arc::new(AtomicBool::new(false));
                let fixture = serve(scripts, stopped.clone()).await;
                for &(name, _) in EXAMPLES {
                    let response: Value = fixture
                        .client()
                        .post(&format!("/ops/script.{name}"), &json!({"name":"Ada"}))
                        .await
                        .unwrap();
                    assert_eq!(response["ok"], true, "{response}");
                    assert_eq!(response["data"]["greeting"], "hi Ada; relocated rows=0");
                }
                fixture.shutdown().await.unwrap();
                assert!(stopped.load(Ordering::SeqCst));
                return;
            }
            let relocated = tempfile::tempdir().unwrap();
            let executable = std::env::current_exe().unwrap();
            let probe = relocated.path().join(executable.file_name().unwrap());
            std::fs::copy(executable, &probe).unwrap();
            std::fs::create_dir(relocated.path().join("config")).unwrap();
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/default.json"),
                relocated.path().join("config/default.json"),
            )
            .unwrap();
            let sources = relocated.path().join("scripts");
            std::fs::create_dir(&sources).unwrap();
            for name in ["monty_example.mty", "python_example.py"] {
                let source = std::fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../scripts")
                        .join(name),
                )
                .unwrap();
                let changed = source.replace("; rows=", "; relocated rows=");
                assert_ne!(changed, source);
                std::fs::write(sources.join(name), changed).unwrap();
            }
            let output = tokio::process::Command::new(probe)
                .args([
                    "--exact",
                    "scripts_follow_relocated_application_sources",
                    "--nocapture",
                ])
                .current_dir(relocated.path())
                .env(PROBE, "1")
                .kill_on_drop(true)
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        },
        &"relocated script sources",
    )
    .await;
}

#[tokio::test]
async fn scripts_return_live_cache_sql_rows_logs_and_access_metadata() {
    await_guarded(
        async {
            let root = tempfile::tempdir().unwrap();
            let data = database(root.path()).await;
            let expected_rows = data.rows;
            let (app, logger) = objects(
                data,
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts"),
            );
            let cache = app.cache.clone();
            let scripts = Arc::new({{project-name | replace: "-", "_"}}_daemon::scripts::build(app).unwrap());
            let stopped = Arc::new(AtomicBool::new(false));
            let fixture = serve(scripts, stopped.clone()).await;
            for &(name, count) in EXAMPLES {
                cache.store(count, Ordering::Relaxed);
                let response: Value = fixture
                    .client()
                    .post(&format!("/ops/script.{name}"), &json!({"name":"Ada"}))
                    .await
                    .unwrap();
                assert_eq!(response["ok"], true, "{response}");
                assert_eq!(
                    response["data"],
                    json!({"greeting":format!("hi Ada; rows={expected_rows}"),"count":count})
                );
            }
            let events = logger.events.lock().unwrap().clone();
            assert_eq!(
                events
                    .iter()
                    .map(|event| event.message.as_deref())
                    .collect::<Vec<_>>(),
                [
                    Some("monty example"),
                    #[cfg(feature = "python")]
                    Some("python example")
                ]
            );
            let spec: Value = fixture.client().get("/openapi.json").await.unwrap();
            #[cfg(not(feature = "python"))]
            assert!(spec["paths"].get("/ops/script.python_example").is_none());
            for &(name, _) in EXAMPLES {
                assert_eq!(
                    spec["paths"][format!("/ops/script.{name}")]["post"]["x-access-mode"],
                    "read-only"
                );
            }
            #[cfg(feature = "mcp")]
            {
                let tools = rpc(&fixture, "tools/list", json!({})).await;
                #[cfg(not(feature = "python"))]
                assert!(
                    tools["result"]["tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|tool| tool["name"] != "script_python_example")
                );
                for &(name, _) in EXAMPLES {
                    let tool = tools["result"]["tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|tool| tool["name"] == format!("script_{name}"))
                        .unwrap();
                    assert_eq!(tool["annotations"]["readOnlyHint"], true);
                    let response = rpc(
                        &fixture,
                        "tools/call",
                        json!({"name":format!("script_{name}"),"arguments":{"name":"Ada"}}),
                    )
                    .await;
                    assert_eq!(
                        response["result"]["structuredContent"]["ok"], true,
                        "{response}"
                    );
                    assert_eq!(
                        response["result"]["structuredContent"]["data"]["count"],
                        EXAMPLES.last().unwrap().1
                    );
                }
            }
            fixture.shutdown().await.unwrap();
            assert!(stopped.load(Ordering::SeqCst));
        },
        &"script example fixture",
    )
    .await;
}

#[tokio::test]
async fn daemon_cleanup_stops_a_channel_gated_monty_call() {
    await_guarded(
        async {
            let (entered, mut events) = tokio::sync::mpsc::unbounded_channel();
            let dropped = Arc::new(AtomicBool::new(false));
            struct Dropped(Arc<AtomicBool>);
            impl Drop for Dropped {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
            let observed = dropped.clone();
            let invoker = monty_invoke::MontyInvoker::new(Default::default())
                .with_async_host_fn("app_config", |_, _| {
                    Box::pin(async { Ok(json!({"greeting":"hi","store":false})) })
                })
                .unwrap()
                .with_async_host_fn("cache_get", |_, _| Box::pin(async { Ok(json!(7)) }))
                .unwrap()
                .with_async_host_fn("log", move |_, _| {
                    let (observed, entered) = (observed.clone(), entered.clone());
                    Box::pin(async move {
                        let _dropped = Dropped(observed);
                        entered.send(()).unwrap();
                        std::future::pending::<Result<Value, monty_invoke::InvokeError>>().await
                    })
                })
                .unwrap();
            let (app, _) = objects(
                Data {
                    path: None,
                    reader: None,
                    rows: 0,
                },
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts"),
            );
            #[cfg(feature = "python")]
            let python = PythonRunner::new(NonZeroUsize::MIN, None).unwrap();
            let scripts = Arc::new(Scripts::with_runners(
                MontyRunner::new(invoker),
                #[cfg(feature = "python")]
                python,
                app,
            ));
            let stopped = Arc::new(AtomicBool::new(false));
            let fixture = serve(scripts.clone(), stopped.clone()).await;
            let call = scripts.call(
                api_types::scripts::MONTY_EXAMPLE,
                api_types::scripts::ScriptExampleReq {
                    name: "held".into(),
                },
            );
            tokio::pin!(call);
            tokio::select! {
                result = &mut call => panic!("host not held: {result:?}"),
                event = events.recv() => assert_eq!(event, Some(())),
            }
            let shutdown = async {
                fixture.shutdown().await.unwrap();
                assert!(dropped.load(Ordering::SeqCst));
                assert!(stopped.load(Ordering::SeqCst));
            };
            let ((), result) = tokio::join!(shutdown, call);
            assert!(result.is_err());
        },
        &"held Monty call and daemon shutdown",
    )
    .await;
}
