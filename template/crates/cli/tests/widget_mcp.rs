//! REST, MCP, and CLI against one fixture. This file is omitted when mcp is off.

use {{project-name | replace: "-", "_"}}_cli::APP_NAME;
use hexide_testing::await_guarded;
use sc_runtime::DaemonConfig;
use sc_runtime::testing::DaemonFixture;
use sc_transport::AppName;
use serde_json::{Value, json};

#[tokio::test]
async fn create_and_get_match_across_rest_mcp_and_cli() {
    await_guarded(exercise(), &"REST, MCP and CLI fixture").await;
}

async fn exercise() {
    let app = AppName::new(APP_NAME).expect("app");
    let fixture = DaemonFixture::start_with(
        daemon::composition::wire(sc_runtime::Daemon::builder(&app, &fixture_config()).stores(
            || async {
                let stores = open_temp().await?;
                {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                let (ai, doctors, ai_drain) = {
                    let config: Value =
                        serde_json::from_str(include_str!("../../../config/default.json"))
                            .map_err(|error| sc_error::standard::err_internal(error.to_string()))?;
                    let ai_config = config["ai"].clone();
                    let ai = daemon::ai::open(
                        &stores,
                        &ai_config,
                        daemon::ai::ProfileOverrides::default(),
                    )
                    .await?;
                    let profiles = daemon::ai::profiles(&ai_config)?;
                    let doctors = sc_command::Doctors::new(daemon::ai::doctor_skip(&ai_config)?)
                        .register(ai.clone())
                        .register(daemon::ai::ConfigDoctor::new("config"))
                        .register(daemon::ai::ProfileCheck::new(profiles.len()))
                        .clone();
                    (ai, doctors, tokio_util::sync::CancellationToken::new())
                };
                #[cfg(feature = "scripts")]
                let scripts = {
                    let config: Value =
                        serde_json::from_str(include_str!("../../../config/default.json"))
                            .map_err(|error| sc_error::standard::err_internal(error.to_string()))?;
                    let mut config = config["scripts"].clone();
                    config["directory"] = json!(
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts")
                    );
                    let logger = std::sync::Arc::new(
                        sc_command::observability::NoopCanonicalLog::named_or_default(APP_NAME),
                    );
                    let scripts = daemon::scripts::app(&stores, config, logger, None)
                        .and_then(daemon::scripts::build)?;
                    std::sync::Arc::new(scripts)
                };
                #[cfg(feature = "cron")]
                let cron = daemon::cron::open(
                    &Value::Null,
                    stores.sqlite_database(),
                    std::sync::Arc::new(
                        sc_command::observability::NoopCanonicalLog::named_or_default(APP_NAME),
                    ),
                )?;
                daemon::composition::RuntimeStores::new(
                    stores,
                    #[cfg(feature = "scripts")]
                    scripts,
                    #[cfg(feature = "cron")]
                    Some(cron),
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    doctors,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai_drain,
                )
            },
        )),
        || async {},
    )
    .await
    .expect("start");
    let endpoint = fixture.endpoint_str();

    let created = rest(&fixture, "/ops/widget.create", json!({ "name": "demo" })).await;
    assert_eq!(created["ok"], true);
    let id = created["data"]["id"].as_str().expect("id").to_owned();
    let mcp_created = mcp_call(&fixture, "widget_create", json!({ "name": "other" })).await;
    assert_eq!(mcp_created["ok"], true);
    let cli_created = cli_json(
        &endpoint,
        &[
            "widget".into(),
            "create".into(),
            "--name".into(),
            "third".into(),
        ],
    )
    .await;
    assert_eq!(cli_created["ok"], true);

    let rest_get = rest(&fixture, "/ops/widget.get", json!({ "id": id })).await;
    let mcp_get = mcp_call(&fixture, "widget_get", json!({ "id": id })).await;
    let cli_get = cli_json(
        &endpoint,
        &["widget".into(), "get".into(), "--id".into(), id],
    )
    .await;
    assert_eq!(rest_get, mcp_get);
    assert_eq!(rest_get, cli_get);

    #[cfg(feature = "scripts")]
    let examples: &[&str] = &[
        "monty_example",
        #[cfg(feature = "python")]
        "python_example",
    ];
    #[cfg(feature = "scripts")]
    for &name in examples {
        let path = format!("/ops/script.{name}");
        let http = rest(&fixture, &path, json!({"name":"Ada"})).await;
        let mcp = mcp_call(&fixture, &format!("script_{name}"), json!({"name":"Ada"})).await;
        let cli = cli_json(
            &endpoint,
            &["script".into(), name.into(), "--name".into(), "Ada".into()],
        )
        .await;
        assert_eq!(http["ok"], true, "{http}");
        assert_eq!(http, mcp);
        assert_eq!(http, cli);
        assert_eq!(http["data"]["count"], 7);
    }

    let missing = json!({ "id": "missing-widget-id" });
    let rest_missing = rest(&fixture, "/ops/widget.get", missing.clone()).await;
    let mcp_missing = mcp_call(&fixture, "widget_get", missing.clone()).await;
    let cli_missing = cli_json(
        &endpoint,
        &[
            "widget".into(),
            "get".into(),
            "--id".into(),
            "missing-widget-id".into(),
        ],
    )
    .await;
    assert_eq!(rest_missing, mcp_missing);
    assert_eq!(rest_missing, cli_missing);
    assert_eq!(rest_missing["error"]["code"], "WIDGET.NOT_FOUND");
    assert_eq!(rest_missing["error"]["class"], "NOT_FOUND");
    assert_eq!(
        rest_missing["error"]["details"]["cause"],
        "the id is not in the store"
    );
    assert_eq!(
        rest_missing["error"]["hints"][0],
        "create the widget, then get the returned id"
    );

    let blank = json!({ "name": " " });
    let rest_blank = rest(&fixture, "/ops/widget.create", blank.clone()).await;
    let mcp_blank = mcp_call(&fixture, "widget_create", blank).await;
    let cli_blank = cli_json(
        &endpoint,
        &[
            "widget".into(),
            "create".into(),
            "--name".into(),
            " ".into(),
        ],
    )
    .await;
    assert_eq!(rest_blank, mcp_blank);
    assert_eq!(rest_blank, cli_blank);
    assert_eq!(rest_blank["error"]["code"], "INPUT.INVALID");
    assert_eq!(rest_blank["error"]["class"], "INVALID_INPUT");
    assert_eq!(rest_blank["error"]["message"], "name is empty or only whitespace");
    assert_eq!(rest_blank["error"]["hints"][0], "Send a non-empty name.");

    let rejected_cursor = mcp_rpc(
        &fixture,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": { "cursor": "not-issued" }
        }),
    )
    .await;
    assert_eq!(rejected_cursor["error"]["code"], -32602);

    let names = tool_names(&fixture).await;
    #[cfg(feature = "cron")]
    {
        assert!(
            names.iter().any(|name| name == "cron_list"),
            "cron_list is missing from the tools registered by composition: {names:?}"
        );
        let listed = mcp_call(&fixture, "cron_list", json!({})).await;
        assert_eq!(listed["ok"], true, "{listed}");
        assert_eq!(listed["data"], json!([]));
    }
    #[cfg(feature = "general-db")]
    {
        for required in ["widget_create", "widget_get", "widget_delete", "delete_row"] {
            assert!(
                names.iter().any(|name| name == required),
                "missing {required} in {names:?}"
            );
        }
        let missing_id = "missing-widget-id";
        let rest_delete = rest(
            &fixture,
            &sc_command::op_path(api_types::WIDGET_DELETE.as_str()).unwrap(),
            json!({ "id": missing_id }),
        )
        .await;
        let rest_row = rest(
            &fixture,
            &sc_command::op_path(api_types::DELETE_ROW.as_str()).unwrap(),
            json!({ "table": "widgets", "id": missing_id }),
        )
        .await;
        let mcp_delete = mcp_call(&fixture, "widget_delete", json!({ "id": missing_id })).await;
        let mcp_row = mcp_call(
            &fixture,
            "delete_row",
            json!({ "table": "widgets", "id": missing_id }),
        )
        .await;
        let cli_delete = cli_json(
            &endpoint,
            &[
                "widget".into(),
                "delete".into(),
                "--id".into(),
                missing_id.into(),
            ],
        )
        .await;
        let cli_row = cli_json(
            &endpoint,
            &[
                "delete".into(),
                "row".into(),
                "widgets".into(),
                missing_id.into(),
            ],
        )
        .await;
        assert_eq!(rest_delete["error"]["code"], "ROW.NOT_FOUND");
        assert_eq!(rest_delete, mcp_delete);
        assert_eq!(rest_delete, cli_delete);
        assert_eq!(rest_row, mcp_row);
        assert_eq!(rest_row, cli_row);
        assert_eq!(rest_delete["error"]["code"], rest_row["error"]["code"]);
        assert_eq!(rest_delete["error"]["class"], rest_row["error"]["class"]);
        assert_eq!(
            rest_delete["error"]["details"],
            rest_row["error"]["details"]
        );
    }
    #[cfg(not(feature = "general-db"))]
    {
        let mut listed = names;
        listed.sort();
        let expected = vec!["widget_create", "widget_get"];
        #[cfg(feature = "scripts")]
        let expected = [
            "script_monty_example",
            #[cfg(feature = "python")]
            "script_python_example",
        ]
        .into_iter()
        .chain(expected)
        .collect::<Vec<_>>();
        #[cfg(feature = "cron")]
        let expected = [
            "cron_add",
            "cron_disable",
            "cron_enable",
            "cron_list",
            "cron_remove",
            "cron_trigger",
        ]
        .into_iter()
        .chain(expected)
        .collect::<Vec<_>>();
        assert_eq!(listed, expected);
        assert!(
            {{project-name | replace: "-", "_"}}_cli::parse(&[
                "delete".into(),
                "row".into(),
                "widgets".into(),
                "missing-widget-id".into(),
            ])
            .is_err(),
            "delete row is registered"
        );
        assert!(
            {{project-name | replace: "-", "_"}}_cli::parse(&[
                "widget".into(),
                "delete".into(),
                "--id".into(),
                "missing-widget-id".into(),
            ])
            .is_err(),
            "widget delete is registered"
        );
        let spec: Value = fixture
            .client()
            .get("/openapi.json")
            .await
            .expect("OpenAPI");
        let paths = spec["paths"].as_object().expect("paths");
        for name in [api_types::WIDGET_DELETE, api_types::DELETE_ROW] {
            let path = sc_command::op_path(name.as_str()).unwrap();
            assert!(!paths.contains_key(&path), "{paths:?}");
        }
    }

    fixture.shutdown().await.expect("shutdown");
}

fn fixture_config() -> DaemonConfig {
    #[cfg(unix)]
    {
        DaemonConfig::default()
    }
    #[cfg(not(unix))]
    {
        let mut config = DaemonConfig::default();
        // Port 0 binds an ephemeral port. The fixture reads the bound address
        // from the listener after `sc-transport` accepts the socket.
        config.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        config
    }
}

include!("open/{{db}}.rs");

async fn rest(fixture: &DaemonFixture, path: &str, body: Value) -> Value {
    fixture.client().post(path, &body).await.expect("rest")
}

async fn cli_json(endpoint: &str, tail: &[String]) -> Value {
    let mut args = vec!["--json".into(), "--endpoint".into(), endpoint.to_owned()];
    args.extend(tail.iter().cloned());
    match {{project-name | replace: "-", "_"}}_cli::parse(&args) {
        Ok({{project-name | replace: "-", "_"}}_cli::Command::Op(operation)) => {
            let (_code, text) = {{project-name | replace: "-", "_"}}_cli::execute(operation).await;
            serde_json::from_str(&text).expect("cli json")
        }
        Ok({{project-name | replace: "-", "_"}}_cli::Command::DaemonStart { .. })
        | Ok({{project-name | replace: "-", "_"}}_cli::Command::Help { .. }) => {
            panic!("expected a report-only operation")
        }
        Err(error) => panic!("unexpected CLI parse failure: {error}"),
    }
}

async fn tool_names(fixture: &DaemonFixture) -> Vec<String> {
    let body = mcp_rpc(
        fixture,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        }),
    )
    .await;
    body["result"]["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool.get("name").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

async fn mcp_call(fixture: &DaemonFixture, name: &str, arguments: Value) -> Value {
    let body = mcp_rpc(
        fixture,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }),
    )
    .await;
    find_envelope(&body).cloned().expect("envelope")
}

async fn mcp_rpc(fixture: &DaemonFixture, payload: Value) -> Value {
    let endpoint = fixture.endpoint();
    let mut builder = reqwest::Client::builder();
    let url = match endpoint {
        sc_transport::Endpoint::Tcp(addr) => format!("http://{addr}/mcp"),
        sc_transport::Endpoint::Uds(path) => {
            #[cfg(unix)]
            {
                builder = builder.unix_socket(path.clone());
            }
            #[cfg(not(unix))]
            let _ = path;
            "http://localhost/mcp".to_owned()
        }
        _ => "http://localhost/mcp".to_owned(),
    };
    let http = builder.build().expect("client");
    let response = http
        .post(url)
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .json(&payload)
        .send()
        .await
        .expect("mcp");
    assert!(response.status().is_success(), "{}", response.status());
    response.json().await.expect("mcp json")
}

fn find_envelope(value: &Value) -> Option<&Value> {
    let looks_like_envelope = value.get("version").is_some()
        && value.get("ok").is_some()
        && value.get("data").is_some()
        && value.get("error").is_some();
    if looks_like_envelope {
        return Some(value);
    }
    match value {
        Value::Object(map) => map.values().find_map(find_envelope),
        Value::Array(items) => items.iter().find_map(find_envelope),
        _ => None,
    }
}
