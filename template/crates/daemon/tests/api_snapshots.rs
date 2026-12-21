#[path = "support/snapshots.rs"]
mod snapshots;

use serde_json::Value;

fn committed(file: &str) -> String {
    std::fs::read_to_string(snapshots::api_dir().join(file))
        .unwrap_or_else(|error| panic!("api/{file}: {error}; run `just api-bless`"))
}

#[test]
fn committed_openapi_matches_code() {
    let (openapi, _) = snapshots::snapshots().expect("regenerate API snapshots");
    assert_eq!(
        committed("openapi.json"),
        openapi,
        "api/openapi.json is stale; run `just api-bless`"
    );
}

#[test]
fn committed_tools_match_code() {
    let (_, tools) = snapshots::snapshots().expect("regenerate API snapshots");
    if let Some(tools) = tools {
        assert_eq!(
            committed("mcp-tools.json"),
            tools,
            "api/mcp-tools.json is stale; run `just api-bless`"
        );
    } else {
        assert!(!snapshots::api_dir().join("mcp-tools.json").exists());
    }
}

#[test]
fn no_empty_descriptions() {
    fn described(subject: &str, value: &Value) {
        assert!(
            value["description"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty()),
            "missing description for {subject}"
        );
    }
    let openapi: Value = serde_json::from_str(&committed("openapi.json")).expect("OpenAPI");
    for (path, item) in openapi["paths"].as_object().expect("paths") {
        for method in ["get", "post"] {
            if let Some(operation) = item.get(method) {
                described(path, operation);
            }
        }
    }
    if daemon::MCP_ENABLED {
        let tools: Vec<Value> =
            serde_json::from_str(&committed("mcp-tools.json")).expect("MCP tools");
        assert!(!tools.is_empty());
        for tool in &tools {
            described(tool["name"].as_str().expect("tool name"), tool);
        }
    }
}
