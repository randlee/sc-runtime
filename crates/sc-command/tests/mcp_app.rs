use sc_command::mcp_app::{self, ViewUri};
use serde_json::Value;

const VIEW: ViewUri = match ViewUri::new("ui://weather-server/dashboard-template") {
    Some(value) => value,
    None => panic!("valid View URI"),
};
const INVALID_HTTPS: Option<ViewUri> = ViewUri::new("https://x");
const EMPTY: Option<ViewUri> = ViewUri::new("");
const INVALID_SCHEME: Option<ViewUri> = ViewUri::new("ui:/x");
const EMPTY_REMAINDER: Option<ViewUri> = ViewUri::new("ui://");

#[test]
fn view_uri_rejects_invalid() {
    assert!(INVALID_HTTPS.is_none());
    assert!(EMPTY.is_none());
    assert!(INVALID_SCHEME.is_none());
    assert!(EMPTY_REMAINDER.is_none());
    assert_eq!(VIEW.as_str(), "ui://weather-server/dashboard-template");
}

#[test]
fn helpers_match_specification_and_spike_fixtures() {
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/mcp-app/expected.json")).unwrap();
    assert_eq!(mcp_app::MIME, "text/html;profile=mcp-app");
    assert_eq!(
        serde_json::to_value(mcp_app::resource(&VIEW, "weather_dashboard")).unwrap(),
        expected["resource"]
    );
    assert_eq!(
        serde_json::to_value(mcp_app::contents(&VIEW, "<!DOCTYPE html><html>...</html>")).unwrap(),
        expected["contents"]
    );
    assert_eq!(
        serde_json::to_value(mcp_app::tool_meta(&VIEW)).unwrap(),
        expected["tool_meta"]
    );
    assert_eq!(
        serde_json::to_value(mcp_app::capabilities()).unwrap(),
        expected["capabilities"]
    );
}

#[test]
fn optional_example_fields_are_not_emitted() {
    let resource = serde_json::to_value(mcp_app::resource(&VIEW, "weather_dashboard")).unwrap();
    let contents =
        serde_json::to_value(mcp_app::contents(&VIEW, "<!DOCTYPE html><html>...</html>")).unwrap();
    let meta = serde_json::to_value(mcp_app::tool_meta(&VIEW)).unwrap();
    assert!(resource.get("description").is_none());
    assert!(contents["contents"][0].get("_meta").is_none());
    assert!(meta["ui"].get("visibility").is_none());
}
