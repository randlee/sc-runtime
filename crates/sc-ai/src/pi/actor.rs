use super::{
    child,
    map::{self, Mapper, Step},
    unavailable,
};
use crate::{
    AiSessionHandle, ApprovalResolution, BackendEvent, EventSink, RunId, RunOutcome, RunStart,
    SessionBinding,
};
use async_trait::async_trait;
use sc_error::Error;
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

pub(super) struct PiHandle {
    tx: mpsc::Sender<Command>,
    cancel: CancellationToken,
    task: Option<JoinHandle<Result<(), Error>>>,
}
struct Active {
    run: RunId,
    sink: EventSink,
}
struct Actor {
    binding: SessionBinding,
    native_ref: String,
    child: Option<sc_invoke::Session>,
    closing: Option<JoinHandle<Result<(), Error>>>,
    mapper: Mapper,
    active: Option<Active>,
    draining: bool,
}

pub(super) fn spawn(binding: SessionBinding, native_ref: String) -> PiHandle {
    let cancel = CancellationToken::new();
    let (tx, rx) = mpsc::channel(16);
    let actor = Actor {
        mapper: Mapper::new(binding.profile.permission),
        binding,
        native_ref,
        child: None,
        closing: None,
        active: None,
        draining: false,
    };
    let task = tokio::spawn(actor.run(rx, cancel.clone()));
    PiHandle {
        tx,
        cancel,
        task: Some(task),
    }
}
impl PiHandle {
    async fn command(&self, build: impl FnOnce(Reply) -> Command) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(build(tx)).await.map_err(|_| unavailable())?;
        rx.await.map_err(|_| crate::error::outcome_unknown())?
    }
}
#[async_trait]
impl AiSessionHandle for PiHandle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        self.command(|r| Command::Start(start, sink, r)).await
    }
    async fn interrupt(&mut self, run: RunId) -> Result<(), Error> {
        self.command(|r| Command::Interrupt(run, r)).await
    }
    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error> {
        self.command(|r| Command::Decide(resolution, r)).await
    }
    async fn close(&mut self) -> Result<(), Error> {
        self.cancel.cancel();
        if let Some(task) = self.task.take() {
            task.await.map_err(|e| unavailable().with_source(e))??;
        }
        Ok(())
    }
}
impl Drop for PiHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

async fn next(child: Option<&mut sc_invoke::Session>) -> Result<Option<String>, Error> {
    match child {
        Some(child) => child.next_line().await,
        None => std::future::pending().await,
    }
}
async fn closed(task: Option<&mut JoinHandle<Result<(), Error>>>) -> Result<(), Error> {
    match task {
        Some(task) => task
            .await
            .map_err(|error| unavailable().with_source(error))?,
        None => std::future::pending().await,
    }
}
impl Actor {
    fn begin_closing(&mut self) {
        self.draining = true;
        if let Some(mut child) = self.child.take() {
            self.closing = Some(tokio::spawn(async move { child.wait().await.map(|_| ()) }));
        }
    }
    fn finish(&mut self, outcome: RunOutcome) {
        if let Some(active) = self.active.take() {
            let _ = active.sink.send(BackendEvent::Finished(outcome));
        }
    }
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<Command>,
        cancel: CancellationToken,
    ) -> Result<(), Error> {
        let result = loop {
            let step = tokio::select! {
                biased;
                _ = cancel.cancelled() => break Ok(()),
                command = rx.recv() => match command { Some(command) => self.command(command).await, None => break Ok(()) },
                result = closed(self.closing.as_mut()) => { self.closing = None; self.draining = false; result },
                line = next(self.child.as_mut()) => self.receive(line).await,
            };
            if let Err(error) = step {
                break Err(error);
            }
        };
        self.finish(RunOutcome::Unknown);
        if let Some(task) = self.closing.take() {
            task.await
                .map_err(|error| unavailable().with_source(error))??;
        }
        if let Some(mut child) = self.child.take() {
            for line in self.mapper.dismiss_all() {
                let _ = child.send_line(&line).await;
            }
            let _ = child.wait().await;
        }
        result
    }
    async fn command(&mut self, command: Command) -> Result<(), Error> {
        match command {
            Command::Start(start, sink, reply) => {
                if self.active.is_some() || self.draining {
                    let _ = reply.send(Err(crate::error::command_conflict()));
                    return Ok(());
                }
                if self.child.is_none() {
                    match child::spawn(
                        &self.binding.profile,
                        self.binding.env.expose().clone(),
                        &self.native_ref,
                        self.binding.profile.permission,
                        CancellationToken::new(),
                    )
                    .await
                    {
                        Ok(child) => self.child = Some(child),
                        Err(e) => {
                            let _ = reply.send(Err(e));
                            return Ok(());
                        }
                    }
                }
                self.mapper = Mapper::new(self.binding.profile.permission);
                self.active = Some(Active {
                    run: start.run_id,
                    sink,
                });
                let result = match self.child.as_mut() {
                    Some(child) => child.send_line(&map::prompt(&start.input)).await,
                    None => Err(unavailable()),
                };
                if result.is_err() {
                    self.finish(RunOutcome::Unknown);
                }
                let _ = reply.send(result);
            }
            Command::Interrupt(run, reply) => {
                if self.active.as_ref().is_some_and(|active| active.run == run) {
                    let result = match self.child.as_mut() {
                        Some(child) => child.send_line(&map::abort()).await,
                        None => Err(unavailable()),
                    };
                    self.mapper.mark_interrupted();
                    self.finish(RunOutcome::Interrupted);
                    self.draining = true;
                    let _ = reply.send(result);
                } else {
                    let _ = reply.send(Ok(()));
                }
            }
            Command::Decide(resolution, reply) => {
                let result = if self.active.is_none() {
                    Err(crate::error::command_conflict())
                } else if let Some(line) = self.mapper.decide(&resolution) {
                    match self.child.as_mut() {
                        Some(child) => child.send_line(&line).await,
                        None => Err(unavailable()),
                    }
                } else {
                    Err(crate::error::command_conflict())
                };
                let _ = reply.send(result);
            }
        }
        Ok(())
    }
    async fn receive(&mut self, line: Result<Option<String>, Error>) -> Result<(), Error> {
        let line = match line {
            Ok(Some(line)) => line,
            Ok(None) => {
                self.finish(RunOutcome::Unknown);
                self.begin_closing();
                return Ok(());
            }
            Err(e) => {
                self.finish(RunOutcome::Unknown);
                return Err(e);
            }
        };
        if self.active.is_none()
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&line)
            && value["type"] == "ask_request"
            && let Some(id) = value["id"].as_str()
        {
            if let Some(child) = &mut self.child {
                child.send_line(&serde_json::json!({"type":"ask_response", "requestId":id, "dismissed":true}).to_string()).await?;
            }
            return Ok(());
        }
        let is_agent_end = serde_json::from_str::<serde_json::Value>(&line)
            .is_ok_and(|value| value["type"] == "agent_end");
        for step in self.mapper.line(&line) {
            match step {
                Step::Reply(line) => {
                    if let Some(child) = &mut self.child {
                        child.send_line(&line).await?;
                    }
                }
                Step::Event(BackendEvent::Finished(outcome)) => {
                    if self.draining {
                        if is_agent_end {
                            self.begin_closing();
                        }
                    } else {
                        self.finish(outcome);
                    }
                }
                Step::Event(event) => {
                    if let Some(active) = &self.active {
                        active.sink.send(event)?;
                    }
                }
            }
        }
        Ok(())
    }
}
