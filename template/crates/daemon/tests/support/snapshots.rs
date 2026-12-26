//! Shared registration and encoding for the generated API files and their comparison test.

use serde_json::{Value, json};

pub(super) fn snapshots() -> Result<(String, Option<String>), Box<dyn std::error::Error>> {
    let (openapi, tools) = {{project-name | replace: "-", "_"}}_daemon::ops::describe().map_err(|error| error.to_string())?;
    let mut openapi = serde_json::to_value(openapi)?;
    // OpenAPI metadata must be independent of the executable target (writer vs. integration test).
    openapi["info"] = json!({"title": {{project-name | replace: "-", "_"}}_daemon::APP_NAME, "version": env!("CARGO_PKG_VERSION")});
    let tools = {{project-name | replace: "-", "_"}}_daemon::MCP_ENABLED
        .then(|| pretty(Value::Array(tools)))
        .transpose()?;
    Ok((pretty(openapi)?, tools))
}

pub(super) fn api_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api")
}

fn pretty(mut value: Value) -> Result<String, serde_json::Error> {
    value.sort_all_objects();
    serde_json::to_string_pretty(&value).map(|text| text + "\n")
}
