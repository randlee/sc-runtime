use super::{MIN_CODEX_VERSION, unavailable};
use sc_error::Error;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn parse_version(user_agent: Option<&str>) -> Option<(&str, (u32, u32, u32))> {
    let version = user_agent?.rsplit_once('/')?.1.split_whitespace().next()?;
    let mut parts = version.split('.');
    let parsed = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if parts.next().is_some() {
        return None;
    }
    Some((version, parsed))
}

pub(super) struct Wire {
    session: sc_invoke::Session,
    cancel: CancellationToken,
    next_id: u64,
}
impl Wire {
    pub(super) async fn connect(
        spec: &sc_invoke::LaunchSpec,
        env: sc_invoke::Env,
        cancel: CancellationToken,
    ) -> Result<Self, Error> {
        let session = sc_invoke::spawn_session(spec, env, cancel.clone()).await?;
        let mut wire = Self {
            session,
            cancel,
            next_id: 0,
        };
        let result = wire.initialize().await;
        if result.is_err() {
            let _ = wire.close().await;
        }
        result.map(|()| wire)
    }
    pub(super) async fn send(&mut self, value: Value) -> Result<(), Error> {
        let line = serde_json::to_string(&value).map_err(|e| unavailable().with_source(e))?;
        self.session
            .send_line(&line)
            .await
            .map_err(|e| unavailable().with_source(e))
    }
    pub(super) async fn request(&mut self, method: &str, params: Value) -> Result<u64, Error> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        Ok(id)
    }
    pub(super) async fn next(&mut self) -> Result<Value, Error> {
        let line = self.session.next_line().await?.ok_or_else(unavailable)?;
        serde_json::from_str(&line).map_err(|e| unavailable().with_source(e))
    }
    pub(super) async fn reject(&mut self, id: Value) -> Result<(), Error> {
        self.send(json!({"id":id,"error":{"code":-32601,"message":"Unsupported native request"}}))
            .await
    }
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        let id = self.request(method, params).await?;
        loop {
            let value = self.next().await?;
            if let (Some(_), Some(id)) = (value.get("method"), value.get("id")) {
                self.reject(id.clone()).await?;
            } else if value.get("id").and_then(Value::as_u64) == Some(id) {
                return value.get("result").cloned().ok_or_else(unavailable);
            }
        }
    }
    async fn initialize(&mut self) -> Result<(), Error> {
        let initialized = self
            .call("initialize", json!({"clientInfo":{"name":"sc_ai","title":"sc-ai","version":env!("CARGO_PKG_VERSION")}}))
            .await?;
        let (found, version) = parse_version(initialized["userAgent"].as_str())
            .map(|(found, parsed)| (found.to_owned(), parsed))
            .unwrap_or_else(|| ("unknown".into(), (0, 0, 0)));
        if version < MIN_CODEX_VERSION {
            return Err(crate::error::backend_version_unsupported(
                "codex", "0.180.0", found,
            ));
        }
        self.send(json!({"method":"initialized"})).await?;
        let account = self
            .call("account/read", json!({"refreshToken":false}))
            .await?;
        let needs_auth = account
            .get("requiresOpenaiAuth")
            .and_then(Value::as_bool)
            .ok_or_else(unavailable)?;
        if needs_auth && account.get("account").is_none_or(Value::is_null) {
            return Err(crate::error::codex_unauthenticated());
        }
        Ok(())
    }
    pub(super) async fn close(&mut self) -> Result<(), Error> {
        self.cancel.cancel();
        self.session.wait().await.map(|_| ())
    }
}
