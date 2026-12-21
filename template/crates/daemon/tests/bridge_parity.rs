#![cfg(feature = "ui-desktop")]

use std::cell::Cell;

use sc_runtime_desktop::Bridge;
use serde::Deserialize;
use serde_json::{Value, json};

#[path = "support/hang_guard.rs"]
mod hang_guard;
#[path = "support/project.rs"]
mod project;

#[derive(Deserialize)]
struct Case {
    op: String,
    input: Value,
    expect_ok: bool,
}

#[tokio::test]
async fn desktop_bridge_preserves_http_envelopes() {
    tokio::time::timeout(hang_guard::HANG_GUARD, async {
        let project = project::Project::open()
            .await
            .expect("open generated stores")
            .expect("desktop parity requires the configured databases");
        let fixture = project.serve().await.expect("start fixture daemon");
        let host_called = Cell::new(false);
        let bridge = Bridge::attach_or_host(fixture.endpoint().clone(), |_, _| {
            host_called.set(true);
            async {
                Err(sc_command::OpError::from_code(
                    sc_command::ErrorKind::Internal,
                    "TEST.UNEXPECTED_HOST",
                    "the fixture is already running",
                ))
            }
        })
        .await
        .expect("attach to the fixture daemon");
        assert!(
            !host_called.get(),
            "desktop must attach to the existing daemon"
        );

        let created: Value = fixture
            .client()
            .post("/ops/widget.create", &json!({"name": "desktop parity"}))
            .await
            .expect("create fixture widget");
        let id = created["data"]["id"].as_str().expect("created id");
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../../ui/parity.json"))
            .expect("generated parity cases");
        assert!(!cases.is_empty(), "desktop parity must exercise operations");
        for case in cases {
            let input: Value =
                serde_json::from_str(&case.input.to_string().replace("$CREATED_ID", id))
                    .expect("parity input");
            let path = sc_command::op_path(&case.op).expect("valid parity operation name");
            let http: Value = fixture
                .client()
                .post(&path, &input)
                .await
                .expect("HTTP envelope");
            let desktop = bridge.call(&case.op, input).await;
            assert_eq!(desktop["ok"], case.expect_ok, "desktop {}", case.op);
            assert_eq!(desktop, http, "desktop {}", case.op);
        }
        bridge.shutdown().await.expect("close attached bridge");
        fixture.shutdown().await.expect("fixture shutdown");
    })
    .await
    .expect("desktop parity completed");
}
