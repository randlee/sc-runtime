use super::{unavailable, wire::Wire};
use crate::adapter::bounded;
use crate::{
    AiSessionHandle, ApprovalKind, ApprovalResolution, BackendEvent, Decision, EventSink,
    PermissionMode, RunId, RunOutcome, RunStart,
};
use async_trait::async_trait;
use sc_error::Error;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU64, Ordering},
};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

type Reply = oneshot::Sender<Result<(), Error>>;
enum Command {
    Start(RunStart, EventSink, Reply),
    Interrupt(RunId, Reply),
    Decide(ApprovalResolution, Reply),
}
struct Handle {
    tx: mpsc::Sender<Command>,
    cancel: CancellationToken,
    task: Option<JoinHandle<Result<(), Error>>>,
}
pub(super) fn spawn(
    wire: Wire,
    thread: String,
    cancel: CancellationToken,
    permission: PermissionMode,
) -> impl AiSessionHandle {
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    let (tx, rx) = mpsc::channel(16);
    let actor = Actor {
        wire,
        thread,
        permission,
        generation: GENERATION.fetch_add(1, Ordering::Relaxed),
        route_id: 0,
        active: None,
        routes: BTreeMap::new(),
        start_request: None,
        interrupt_request: None,
    };
    let task = tokio::spawn(actor.run(rx, cancel.clone()));
    Handle {
        tx,
        cancel,
        task: Some(task),
    }
}
impl Handle {
    async fn command(&self, build: impl FnOnce(Reply) -> Command) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(build(tx)).await.map_err(|_| unavailable())?;
        rx.await.map_err(|_| crate::error::outcome_unknown())?
    }
}
#[async_trait]
impl AiSessionHandle for Handle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        self.command(|reply| Command::Start(start, sink, reply))
            .await
    }
    async fn interrupt(&mut self, run: RunId) -> Result<(), Error> {
        self.command(|reply| Command::Interrupt(run, reply)).await
    }
    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error> {
        self.command(|reply| Command::Decide(resolution, reply))
            .await
    }
    async fn close(&mut self) -> Result<(), Error> {
        self.cancel.cancel();
        if let Some(task) = self.task.take() {
            task.await.map_err(|e| unavailable().with_source(e))??;
        }
        Ok(())
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
struct Active {
    run: RunId,
    sink: EventSink,
    turn: Option<String>,
    tools: BTreeSet<String>,
    finished_tools: BTreeSet<String>,
    interrupt: Vec<Reply>,
    interrupt_sent: bool,
}
struct Route {
    request: Value,
    item: String,
    submitted: bool,
    reply: Option<Reply>,
}
struct Actor {
    wire: Wire,
    thread: String,
    permission: PermissionMode,
    generation: u64,
    route_id: u64,
    active: Option<Active>,
    routes: BTreeMap<String, Route>,
    start_request: Option<u64>,
    interrupt_request: Option<u64>,
}
impl Actor {
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<Command>,
        cancel: CancellationToken,
    ) -> Result<(), Error> {
        let result = loop {
            let result = tokio::select! {
                _ = cancel.cancelled() => break Ok(()),
                command = rx.recv() => match command {
                    Some(command) => self.command(command).await,
                    None => break Ok(()),
                },
                value = self.wire.next() => match value {
                    Ok(value) => self.receive(value).await,
                    Err(error) => Err(error),
                },
            };
            if result.is_err() {
                break result;
            }
        };
        self.finish(RunOutcome::Unknown);
        result.and(self.wire.close().await)
    }
    fn finish(&mut self, outcome: RunOutcome) {
        for (_, mut route) in std::mem::take(&mut self.routes) {
            if let Some(reply) = route.reply.take() {
                let _ = reply.send(Err(crate::error::outcome_unknown()));
            }
        }
        self.start_request = None;
        self.interrupt_request = None;
        if let Some(active) = self.active.take() {
            for reply in active.interrupt {
                let _ = reply.send(Ok(()));
            }
            let _ = active.sink.send(BackendEvent::Finished(outcome));
        }
    }
    async fn command(&mut self, command: Command) -> Result<(), Error> {
        match command {
            Command::Start(start, sink, reply) => {
                if self.start_request.is_some() || self.active.is_some() {
                    let _ = reply.send(Err(crate::error::command_conflict()));
                    return Ok(());
                }
                self.active = Some(Active {
                    run: start.run_id,
                    sink,
                    turn: None,
                    tools: BTreeSet::new(),
                    finished_tools: BTreeSet::new(),
                    interrupt: Vec::new(),
                    interrupt_sent: false,
                });
                let result = self
                    .wire
                    .request(
                        "turn/start",
                        json!({"threadId":self.thread,
                    "input":[{"type":"text","text":start.input}]}),
                    )
                    .await;
                match result {
                    Ok(id) => {
                        self.start_request = Some(id);
                        let _ = reply.send(Ok(()));
                    }
                    Err(error) => {
                        let _ = reply.send(Err(crate::error::outcome_unknown().with_source(error)));
                        return Err(unavailable());
                    }
                }
            }
            Command::Interrupt(run, reply) => {
                if let Some(active) = &mut self.active
                    && active.run == run
                {
                    active.interrupt.push(reply);
                    return self.interrupt().await;
                }
                let _ = reply.send(Ok(()));
            }
            Command::Decide(resolution, reply) => self.decide(resolution, reply).await?,
        }
        Ok(())
    }
    async fn interrupt(&mut self) -> Result<(), Error> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        if active.interrupt.is_empty() || active.interrupt_sent {
            return Ok(());
        }
        let Some(turn) = &active.turn else {
            return Ok(());
        };
        active.interrupt_sent = true;
        let id = self
            .wire
            .request(
                "turn/interrupt",
                json!({"threadId":self.thread,"turnId":turn}),
            )
            .await?;
        self.interrupt_request = Some(id);
        Ok(())
    }
    async fn decide(&mut self, resolution: ApprovalResolution, reply: Reply) -> Result<(), Error> {
        let route = self
            .routes
            .get_mut(&resolution.native_request)
            .filter(|route| !route.submitted);
        let Some(route) = route else {
            let _ = reply.send(Err(crate::error::command_conflict()));
            return Ok(());
        };
        route.submitted = true;
        route.reply = Some(reply);
        let decision = match resolution.decision {
            Decision::Approve => "accept",
            Decision::Decline => "decline",
        };
        self.wire
            .send(json!({"id":route.request,"result":{"decision":decision}}))
            .await
    }
    async fn receive(&mut self, value: Value) -> Result<(), Error> {
        if let Some(method) = value.get("method").and_then(Value::as_str) {
            let params = &value["params"];
            if let Some(id) = value.get("id") {
                return self.request(method, id.clone(), params).await;
            }
            if method == "serverRequest/resolved" {
                if params["threadId"] == self.thread {
                    self.routes
                        .retain(|_, route| route.request != params["requestId"] || route.submitted);
                }
                return Ok(());
            }
            return self.notification(method, params).await;
        }
        self.response(value).await
    }
    async fn response(&mut self, value: Value) -> Result<(), Error> {
        let Some(id) = value.get("id").and_then(Value::as_u64) else {
            return Ok(());
        };
        if self.start_request == Some(id) {
            self.start_request = None;
            if value.get("error").is_some() {
                let unknown = self.active.as_ref().is_some_and(|a| a.turn.is_some());
                self.finish(if unknown {
                    RunOutcome::Unknown
                } else {
                    RunOutcome::Failed {
                        code: crate::error::BACKEND_UNAVAILABLE,
                    }
                });
            } else {
                let turn = value
                    .pointer("/result/turn/id")
                    .and_then(Value::as_str)
                    .ok_or_else(unavailable)?;
                self.bind_turn(turn);
                self.interrupt().await?;
            }
        } else if self.interrupt_request == Some(id) {
            self.interrupt_request = None;
            if let Some(active) = &mut self.active {
                for reply in active.interrupt.drain(..) {
                    let result = if value.get("error").is_some() {
                        Err(unavailable())
                    } else {
                        Ok(())
                    };
                    let _ = reply.send(result);
                }
            }
        }
        Ok(())
    }
    fn bind_turn(&mut self, turn: &str) {
        // A turn/started notification may precede its RPC response. Both use this
        // one pending bind; the first id also releases an early interrupt.
        if let Some(active) = &mut self.active {
            active.turn.get_or_insert_with(|| turn.to_owned());
        }
    }
    async fn request(&mut self, method: &str, id: Value, params: &Value) -> Result<(), Error> {
        let kind = match method {
            "item/commandExecution/requestApproval" => ApprovalKind::Command,
            "item/fileChange/requestApproval" => ApprovalKind::FileChange,
            _ => return self.wire.reject(id).await,
        };
        let active_is_current = self.active.as_ref().is_some_and(|a| {
            params["threadId"] == self.thread
                && a.turn
                    .as_deref()
                    .is_some_and(|turn| params["turnId"] == turn)
        });
        if !active_is_current {
            return self.wire.reject(id).await;
        }
        let Some(item) = params["itemId"].as_str() else {
            return self.wire.reject(id).await;
        };
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.finished_tools.contains(item))
            || self.routes.values().any(|route| route.request == id)
        {
            return Ok(());
        }
        if self.permission == PermissionMode::Auto {
            return self
                .wire
                .send(json!({"id":id,"result":{"decision":"accept"}}))
                .await;
        }
        self.route_id += 1;
        let token = format!("{}:{}", self.generation, self.route_id);
        let summary = params["command"]
            .as_str()
            .or_else(|| params["reason"].as_str())
            .unwrap_or("Codex requests approval");
        let Some(active) = &self.active else {
            return self.wire.reject(id).await;
        };
        active.sink.send(BackendEvent::ApprovalRequested {
            native_request: token.clone(),
            kind,
            summary: bounded(summary),
        })?;
        self.routes.insert(
            token,
            Route {
                request: id,
                item: item.into(),
                submitted: false,
                reply: None,
            },
        );
        Ok(())
    }
    async fn notification(&mut self, method: &str, params: &Value) -> Result<(), Error> {
        if params["threadId"] != self.thread {
            return Ok(());
        }
        if method == "turn/started" {
            if self.start_request.is_some() {
                self.bind_turn(
                    params
                        .pointer("/turn/id")
                        .and_then(Value::as_str)
                        .ok_or_else(unavailable)?,
                );
                self.interrupt().await?;
            }
            return Ok(());
        }
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        let turn = if method == "turn/completed" {
            params.pointer("/turn/id")
        } else {
            params.get("turnId")
        };
        if active.turn.is_none() || turn.and_then(Value::as_str) != active.turn.as_deref() {
            return Ok(());
        }
        match method {
            "item/agentMessage/delta" => active.sink.send(BackendEvent::TextDelta {
                text: params["delta"].as_str().ok_or_else(unavailable)?.into(),
            })?,
            "item/started" | "item/completed" => self.item(method, &params["item"])?,
            "turn/completed" => {
                let outcome = match params.pointer("/turn/status").and_then(Value::as_str) {
                    Some("completed") => RunOutcome::Completed,
                    Some("interrupted") => RunOutcome::Interrupted,
                    Some("failed") => RunOutcome::Failed {
                        code: crate::error::BACKEND_UNAVAILABLE,
                    },
                    _ => RunOutcome::Unknown,
                };
                self.finish(outcome);
            }
            _ => {} // Reasoning and other native internals never become transcript events.
        }
        Ok(())
    }
    fn item(&mut self, method: &str, item: &Value) -> Result<(), Error> {
        let kind = item["type"].as_str().unwrap_or_default();
        if !matches!(
            kind,
            "commandExecution" | "fileChange" | "mcpToolCall" | "dynamicToolCall"
        ) {
            return Ok(());
        }
        let id = item["id"].as_str().ok_or_else(unavailable)?;
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        if active.tools.insert(id.into()) {
            active.sink.send(BackendEvent::ToolStarted {
                tool_id: id.into(),
                name: kind.into(),
                input: bounded(
                    item["command"]
                        .as_str()
                        .or_else(|| item["tool"].as_str())
                        .unwrap_or(kind),
                ),
            })?;
        }
        if method == "item/completed" && active.finished_tools.insert(id.into()) {
            let output = item
                .get("aggregatedOutput")
                .or_else(|| item.get("output"))
                .filter(|v| !v.is_null());
            let output = output
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .unwrap_or_default();
            active.sink.send(BackendEvent::ToolFinished {
                tool_id: id.into(),
                ok: item["status"] == "completed"
                    && item["exitCode"].as_i64().is_none_or(|code| code == 0),
                output: bounded(&output),
            })?;
            self.routes.retain(|_, route| {
                if route.item != id {
                    return true;
                }
                if let Some(reply) = route.reply.take() {
                    let _ = reply.send(Ok(()));
                }
                false
            });
        }
        Ok(())
    }
}
