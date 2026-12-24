use std::future::Future;

use axum::{Json, routing::post};
use rmcp::{
    handler::server::{
        common::schema_for_type,
        router::tool::{ToolRoute, ToolRouter},
        wrapper::Parameters,
    },
    model::{Tool, ToolAnnotations},
};
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{
        Content, HttpMethod, Ref, Required,
        extensions::Extensions,
        path::{OperationBuilder, PathItem, PathsBuilder},
        request_body::RequestBodyBuilder,
        response::ResponseBuilder,
    },
};
use utoipa_axum::router::OpenApiRouter;

use crate::{Envelope, ErrorKind, IntoMcp, OpError, OpName, op_path, tool_name};

/// Selects the surfaces on which to register an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surfaces {
    /// Register the HTTP route and its OpenAPI operation.
    pub http: bool,
    /// Register the MCP tool.
    pub mcp: bool,
}

impl Surfaces {
    /// Register both surfaces.
    pub const ALL: Self = Self {
        http: true,
        mcp: true,
    };

    /// Disable HTTP.
    pub const fn without_http(mut self) -> Self {
        self.http = false;
        self
    }

    /// Disable MCP.
    pub const fn without_mcp(mut self) -> Self {
        self.mcp = false;
        self
    }
}

/// Whether an operation changes state, published as op metadata.
///
/// MCP tools carry it as the `readOnlyHint` annotation (`true` for
/// [`AccessMode::ReadOnly`], `false` for [`AccessMode::ReadWrite`]); HTTP
/// operations carry it as the OpenAPI extension `x-access-mode`. An operation
/// registered without a mode publishes neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessMode {
    /// The operation never modifies state.
    ReadOnly,
    /// The operation may modify state.
    ReadWrite,
}

impl AccessMode {
    /// The `x-access-mode` value: `read-only` or `read-write`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::ReadWrite => "read-write",
        }
    }
}

/// The native routers produced by operation registration.
pub struct Built<S> {
    /// HTTP routes and their OpenAPI document.
    pub http: OpenApiRouter,
    /// MCP tools for the consuming server.
    pub tools: ToolRouter<S>,
}

/// Collects typed operation registrations.
pub struct Ops<S> {
    built: Built<S>,
    names: Vec<OpName>,
    duplicate: Option<OpName>,
}

impl<S: Send + Sync + 'static> Default for Ops<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Send + Sync + 'static> Ops<S> {
    /// Creates an empty set of registrations.
    pub fn new() -> Self {
        Self {
            built: Built {
                http: OpenApiRouter::new(),
                tools: ToolRouter::new(),
            },
            names: Vec::new(),
            duplicate: None,
        }
    }

    /// Adds an operation with one typed request, response and async handler.
    ///
    /// The handler input must be the declared request type:
    ///
    /// ```compile_fail,E0631
    /// use sc_command::{OpError, OpName, Ops, Surfaces};
    /// let mut ops = Ops::<()>::new();
    /// ops.add::<String, String, _, _>(
    ///     OpName::new("widget.create").unwrap(), Surfaces::ALL,
    ///     |_: u64| async { Ok::<String, OpError>(String::new()) },
    /// );
    /// ```
    ///
    /// The handler result must contain the declared response type:
    ///
    /// ```compile_fail,E0271
    /// use sc_command::{OpError, OpName, Ops, Surfaces};
    /// let mut ops = Ops::<()>::new();
    /// ops.add::<String, String, _, _>(
    ///     OpName::new("widget.create").unwrap(), Surfaces::ALL,
    ///     |_: String| async { Ok::<u64, OpError>(0) },
    /// );
    /// ```
    pub fn add<Req, Resp, H, Fut>(
        &mut self,
        name: OpName,
        surfaces: Surfaces,
        handler: H,
    ) -> &mut Self
    where
        Req: DeserializeOwned + JsonSchema + ToSchema + Send + 'static,
        Resp: Serialize + JsonSchema + ToSchema + Send + 'static,
        H: Fn(Req) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<Resp, OpError>> + Send + 'static,
    {
        self.register(name, surfaces, None, handler)
    }

    /// Like [`Ops::add`], and publishes the operation's [`AccessMode`] as the
    /// MCP `readOnlyHint` annotation and the OpenAPI `x-access-mode` extension.
    ///
    /// `Ops` keeps no access-mode table: the mode is written only into the
    /// values it builds.
    pub fn add_with_access<Req, Resp, H, Fut>(
        &mut self,
        name: OpName,
        surfaces: Surfaces,
        access: AccessMode,
        handler: H,
    ) -> &mut Self
    where
        Req: DeserializeOwned + JsonSchema + ToSchema + Send + 'static,
        Resp: Serialize + JsonSchema + ToSchema + Send + 'static,
        H: Fn(Req) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<Resp, OpError>> + Send + 'static,
    {
        self.register(name, surfaces, Some(access), handler)
    }

    fn register<Req, Resp, H, Fut>(
        &mut self,
        name: OpName,
        surfaces: Surfaces,
        access: Option<AccessMode>,
        handler: H,
    ) -> &mut Self
    where
        Req: DeserializeOwned + JsonSchema + ToSchema + Send + 'static,
        Resp: Serialize + JsonSchema + ToSchema + Send + 'static,
        H: Fn(Req) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<Resp, OpError>> + Send + 'static,
    {
        let dotted = name.as_str();
        let tool = tool_name(&name);
        if self.names.iter().any(|other| {
            let name = other.as_str();
            is_prefix(dotted, name) || is_prefix(name, dotted) || tool_name(other) == tool
        }) {
            self.duplicate.get_or_insert(name);
            return self;
        }
        self.names.push(name);
        let input = schema_for_type::<Req>();
        let description = input.get("description").and_then(serde_json::Value::as_str);
        if let Some(path) = op_path(dotted).filter(|_| surfaces.http) {
            let response_name = Envelope::<Resp>::name();
            let mut schemas = vec![
                (Req::name().into_owned(), Req::schema()),
                (response_name.to_string(), Envelope::<Resp>::schema()),
            ];
            Req::schemas(&mut schemas);
            Envelope::<Resp>::schemas(&mut schemas);
            let schema = |name| Content::new(Some(Ref::from_schema_name(name)));
            let request = RequestBodyBuilder::new()
                .required(Some(Required::True))
                .content("application/json", schema(Req::name()));
            let response = ResponseBuilder::new()
                .description("Operation envelope")
                .content("application/json", schema(response_name));
            let operation = OperationBuilder::new()
                .operation_id(Some(dotted))
                .summary(description.and_then(|text| text.lines().next()))
                .description(description)
                .request_body(Some(request.build()))
                .response("200", response)
                .extensions(
                    access.map(|mode| Extensions::from_iter([("x-access-mode", mode.as_str())])),
                );
            let operation = PathItem::new(HttpMethod::Post, operation);
            let paths = PathsBuilder::new().path(path, operation).build();
            let handler = handler.clone();
            let route =
                post(move |Json(req): Json<Req>| async move { Envelope::from(handler(req).await) });
            self.built.http = std::mem::take(&mut self.built.http).routes((schemas, paths, route));
        }
        if surfaces.mcp {
            let mut tool =
                Tool::new_with_raw(tool, description.map(|text| text.to_owned().into()), input);
            if let Some(mode) = access {
                tool =
                    tool.annotate(ToolAnnotations::new().read_only(mode == AccessMode::ReadOnly));
            }
            self.built.tools.add_route(ToolRoute::new(tool, move |Parameters(req): Parameters<Req>| async move {
                handler(req).await.into_mcp()
            }));
        }
        self
    }

    /// Returns the native routers.
    ///
    /// # Errors
    ///
    /// Returns `OPS.DUPLICATE_NAME` when names repeat, a name is a dotted prefix of
    /// another name, or names collide after translation to MCP tool names.
    pub fn build(self) -> Result<Built<S>, OpError> {
        match self.duplicate {
            Some(name) => Err(OpError::from_code(
                ErrorKind::InvalidInput,
                crate::DUPLICATE_NAME_CODE,
                name.as_str(),
            )),
            None => Ok(self.built),
        }
    }
}

fn is_prefix(prefix: &str, name: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with('.'))
}
