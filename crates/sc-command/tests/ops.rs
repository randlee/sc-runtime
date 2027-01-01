use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::{router::tool::ToolRouter, tool::ToolCallContext},
    model::{
        CallToolRequest, CallToolRequestParams, CallToolResponse, ClientJsonRpcMessage,
        ClientRequest, NumberOrString, ServerJsonRpcMessage, ServerResult,
    },
    service::{RequestContext, serve_directly},
    transport::OneshotTransport,
};
use sc_command::{AccessMode, OpName, Ops, Surfaces, codes};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt;
use utoipa::ToSchema;

const CREATE: OpName = match OpName::new("widget.create") {
    Some(name) => name,
    None => panic!("invalid test operation"),
};

/// Creates a widget.
///
/// Names must be nonempty.
#[derive(Deserialize, JsonSchema, ToSchema)]
struct Create {
    name: String,
}

#[derive(Serialize, JsonSchema, ToSchema)]
struct Widget {
    name: String,
}

async fn create(request: Create) -> Result<Widget, sc_error::Error> {
    if request.name.is_empty() {
        return Err(codes::input_invalid("Provide a name"));
    }
    Ok(Widget { name: request.name })
}

struct Server(ToolRouter<Self>);

impl ServerHandler for Server {
    async fn call_tool(
        &self,
        params: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.0
            .call(ToolCallContext::new(self, params, context))
            .await
    }
}

#[test]
fn all_surfaces_register_widget_create() {
    let mut ops = Ops::<Server>::default();
    ops.add(CREATE, Surfaces::ALL, create);
    let built = ops.build().expect("valid registration");
    let document = serde_json::to_value(built.http.get_openapi()).expect("OpenAPI");
    let operation = &document["paths"]["/ops/widget.create"]["post"];
    assert_eq!(operation["operationId"], "widget.create");
    assert_eq!(operation["summary"], "Creates a widget.");
    assert_eq!(
        operation["description"],
        "Creates a widget.\n\nNames must be nonempty."
    );
    assert_eq!(operation["requestBody"]["required"], true);
    assert_eq!(
        operation["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Create"
    );
    assert_eq!(
        operation["responses"]
            .as_object()
            .expect("response map")
            .len(),
        1
    );
    assert_eq!(
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Envelope_Widget"
    );
    assert_eq!(
        document["components"]["schemas"]["Envelope_Widget"]["oneOf"],
        json!([
            {"$ref": "#/components/schemas/EnvelopeSuccess_Widget"},
            {"$ref": "#/components/schemas/EnvelopeFailure"}
        ])
    );
    let tools = built.tools.list_all();
    let [tool] = tools.as_slice() else {
        panic!("expected one tool")
    };
    assert_eq!(tool.name, "widget_create");
    assert_eq!(
        tool.description.as_deref(),
        operation["description"].as_str()
    );
    assert_eq!(tool.input_schema.get("type"), Some(&json!("object")));
    assert!(tool.output_schema.is_none());
    assert!(tool.annotations.is_none());
    assert!(tool.title.is_none());
}

#[test]
fn mcp_disabled_leaves_http() {
    let mut ops = Ops::<Server>::new();
    ops.add(CREATE, Surfaces::ALL.without_mcp(), create);
    let built = ops.build().expect("valid registration");
    assert!(built.tools.list_all().is_empty());
    assert!(
        built
            .http
            .get_openapi()
            .paths
            .paths
            .contains_key("/ops/widget.create")
    );
}

#[test]
fn http_disabled_leaves_mcp() {
    let mut ops = Ops::<Server>::new();
    ops.add(CREATE, Surfaces::ALL.without_http(), create);
    let built = ops.build().expect("valid registration");
    assert!(built.http.get_openapi().paths.paths.is_empty());
    assert_eq!(
        built.tools.list_all().first().expect("tool").name,
        "widget_create"
    );
}

#[tokio::test]
async fn http_and_mcp_envelopes_equal() {
    for (name, status) in [("probe", StatusCode::OK), ("", StatusCode::BAD_REQUEST)] {
        let mut ops = Ops::<Server>::new();
        ops.add(CREATE, Surfaces::ALL, create);
        let built = ops.build().expect("valid registration");
        let input = json!({"name": name});
        let request = Request::post("/ops/widget.create")
            .header("content-type", "application/json")
            .body(Body::from(input.to_string()))
            .expect("HTTP request");
        let (router, _) = built.http.split_for_parts();
        let response = router.oneshot(request).await.expect("HTTP response");
        assert_eq!(response.status(), status);
        let bytes = to_bytes(response.into_body(), 4096)
            .await
            .expect("HTTP body");
        let http: Value = serde_json::from_slice(&bytes).expect("HTTP envelope");

        let params = CallToolRequestParams::new("widget_create")
            .with_arguments(input.as_object().expect("MCP arguments").clone());
        let request = ClientJsonRpcMessage::request(
            ClientRequest::CallToolRequest(CallToolRequest::new(params)),
            NumberOrString::Number(1),
        );
        let (transport, mut responses) = OneshotTransport::<RoleServer>::new(request);
        let server = serve_directly(Server(built.tools), transport, None);
        let response = responses.recv().await.expect("MCP response");
        let ServerJsonRpcMessage::Response(response) = response else {
            panic!("MCP request failed: {response:?}")
        };
        let ServerResult::CallToolResult(result) = response.result else {
            panic!("expected MCP tool result")
        };
        assert_eq!(result.structured_content, Some(http));
        assert_eq!(result.is_error.unwrap_or(false), !status.is_success());
        server.waiting().await.expect("MCP service joined");
    }
}

fn assert_duplicate(first: &'static str, second: &'static str) {
    let mut ops = Ops::<Server>::new();
    for name in [first, second] {
        let name = OpName::new(name).expect("valid operation name");
        ops.add(name, Surfaces::ALL, create);
    }
    let Err(error) = ops.build() else {
        panic!("expected conflicting registration")
    };
    assert_eq!(error.code().wire(), "OPS.DUPLICATE_NAME");
    assert_eq!(error.class().name(), "INVALID_INPUT");
}

#[test]
fn build_rejects_duplicate() {
    assert_duplicate("widget.create", "widget.create");
}

#[test]
fn build_rejects_leaf_prefix() {
    assert_duplicate("widget.create", "widget.create.preview");
    assert_duplicate("widget.create.preview", "widget.create");
}

#[test]
fn build_rejects_tool_name_collision() {
    assert_duplicate("a.b_c", "a_b.c");
}

#[derive(Serialize, JsonSchema, ToSchema)]
struct ProfileView {
    name: String,
}

#[derive(Serialize, JsonSchema, ToSchema)]
struct FindingView {
    message: String,
}

#[test]
fn build_uses_item_type_in_vec_success_components() {
    let mut ops = Ops::<Server>::new();
    ops.add(
        OpName::new("ai.profiles").expect("valid name"),
        Surfaces::ALL.without_mcp(),
        |(): ()| async { Ok::<Vec<ProfileView>, sc_error::Error>(Vec::new()) },
    );
    ops.add(
        OpName::new("system.doctor").expect("valid name"),
        Surfaces::ALL.without_mcp(),
        |(): ()| async { Ok::<Vec<FindingView>, sc_error::Error>(Vec::new()) },
    );

    let built = ops.build().expect("distinct vector item schemas");
    let document = serde_json::to_value(built.http.get_openapi()).expect("OpenAPI");
    let schemas = &document["components"]["schemas"];
    assert_eq!(
        document["paths"]["/ops/ai.profiles"]["post"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"],
        "#/components/schemas/Envelope_Vec_ProfileView"
    );
    assert_eq!(
        document["paths"]["/ops/system.doctor"]["post"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"],
        "#/components/schemas/Envelope_Vec_FindingView"
    );
    assert_eq!(
        schemas["EnvelopeSuccess_Vec_ProfileView"]["properties"]["data"]["items"]["properties"]["name"]
            ["type"],
        "string"
    );
    assert_eq!(
        schemas["EnvelopeSuccess_Vec_FindingView"]["properties"]["data"]["items"]["properties"]["message"]
            ["type"],
        "string"
    );
    for name in ["Vec_ProfileView", "Vec_FindingView"] {
        assert!(
            schemas[name]["description"]
                .as_str()
                .is_some_and(|description| !description.trim().is_empty()),
            "array component {name} needs a description"
        );
    }
}

#[test]
fn build_uses_schemars_names_for_primitive_vec_items() {
    let mut ops = Ops::<Server>::new();
    ops.add(
        OpName::new("list.strings").expect("valid name"),
        Surfaces::ALL.without_mcp(),
        |(): ()| async { Ok::<Vec<String>, sc_error::Error>(Vec::new()) },
    );
    ops.add(
        OpName::new("list.int64").expect("valid name"),
        Surfaces::ALL.without_mcp(),
        |(): ()| async { Ok::<Vec<i64>, sc_error::Error>(Vec::new()) },
    );
    ops.add(
        OpName::new("list.int32").expect("valid name"),
        Surfaces::ALL.without_mcp(),
        |(): ()| async { Ok::<Vec<i32>, sc_error::Error>(Vec::new()) },
    );

    let built = ops.build().expect("distinct primitive vector schemas");
    let document = serde_json::to_value(built.http.get_openapi()).expect("OpenAPI");
    let schemas = &document["components"]["schemas"];
    let names = [
        ("strings", "Vec_Array_of_string"),
        ("int64", "Vec_Array_of_int64"),
        ("int32", "Vec_Array_of_int32"),
    ];

    let mut found = Vec::new();
    for (operation, name) in names {
        let path = format!("/ops/list.{operation}");
        let reference = document["paths"][path.as_str()]["post"]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .expect("response schema reference");
        assert_eq!(reference, format!("#/components/schemas/Envelope_{name}"));
        found.push(name);
        assert!(
            schemas[name]["description"]
                .as_str()
                .is_some_and(|description| !description.trim().is_empty()),
            "array component {name} needs a description"
        );
    }
    found.sort_unstable();
    found.dedup();
    assert_eq!(
        found.len(),
        3,
        "primitive Vec types need distinct components"
    );
}

fn published(mode: Option<AccessMode>, surfaces: Surfaces) -> (Value, Vec<rmcp::model::Tool>) {
    let mut ops = Ops::<Server>::new();
    match mode {
        Some(mode) => ops.add_with_access(CREATE, surfaces, mode, create),
        None => ops.add(CREATE, surfaces, create),
    };
    let built = ops.build().expect("valid registration");
    let document = serde_json::to_value(built.http.get_openapi()).expect("OpenAPI");
    (document, built.tools.list_all())
}

#[test]
fn access_mode_publishes_x_access_mode_and_read_only_hint() {
    for (mode, name, hint) in [
        (AccessMode::ReadOnly, "read-only", true),
        (AccessMode::ReadWrite, "read-write", false),
    ] {
        assert_eq!(mode.as_str(), name);
        let (document, tools) = published(Some(mode), Surfaces::ALL);
        let operation = &document["paths"]["/ops/widget.create"]["post"];
        assert_eq!(operation["x-access-mode"], name);
        assert_eq!(operation["operationId"], "widget.create");
        let annotations = tools[0].annotations.as_ref().expect("annotations");
        assert_eq!(annotations.read_only_hint, Some(hint));
        // Only readOnlyHint is published.
        assert_eq!(
            serde_json::to_value(annotations).expect("annotations"),
            json!({"readOnlyHint": hint})
        );
    }
}

#[test]
fn unmarked_operation_publishes_no_access_metadata() {
    let (document, tools) = published(None, Surfaces::ALL);
    let operation = document["paths"]["/ops/widget.create"]["post"]
        .as_object()
        .expect("operation");
    assert!(!operation.contains_key("x-access-mode"));
    assert!(tools[0].annotations.is_none());
}

#[test]
fn access_mode_respects_surface_selection() {
    let (document, tools) = published(Some(AccessMode::ReadOnly), Surfaces::ALL.without_mcp());
    assert!(tools.is_empty());
    assert_eq!(
        document["paths"]["/ops/widget.create"]["post"]["x-access-mode"],
        "read-only"
    );
    let (document, tools) = published(Some(AccessMode::ReadOnly), Surfaces::ALL.without_http());
    assert!(
        document["paths"]
            .as_object()
            .is_none_or(|paths| paths.is_empty())
    );
    assert_eq!(
        tools[0].annotations.as_ref().unwrap().read_only_hint,
        Some(true)
    );
}
