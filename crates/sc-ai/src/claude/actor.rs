//! Serial command and child-output actor for one Claude conversation.
use super::{
    argv::{self, SessionFlag},
    child::Child,
    map::{Mapper, Step},
};
use crate::{
    AiSessionHandle, ApprovalResolution, BackendEvent, EventSink, PermissionMode, RunId,
    RunOutcome, RunStart,
};
use async_trait::async_trait;
use sc_error::Error;
use serde_json::Value;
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
    Close(Reply),
}

/// Live session handle. Child processes start lazily on the first run.
pub(super) struct ClaudeHandle {
    tx: mpsc::Sender<Command>,
    cancel: CancellationToken,
    task: Option<JoinHandle<Result<(), Error>>>,
}

impl ClaudeHandle {
    pub(super) fn new(
        launch: sc_invoke::LaunchSpec,
        env: sc_invoke::Env,
        model: Option<String>,
        permission: PermissionMode,
        native_id: String,
        resume: bool,
    ) -> Self {
        let cancel = CancellationToken::new();
        let (tx, rx) = mpsc::channel(16);
        let actor = Actor {
            launch,
            env,
            model,
            permission,
            native_id,
            resume,
            child: None,
            mapper: None,
            active: None,
            busy_after_interrupt: false,
        };
        let task = tokio::spawn(actor.run(rx, cancel.clone()));
        Self {
            tx,
            cancel,
            task: Some(task),
        }
    }

    async fn command(&self, build: impl FnOnce(Reply) -> Command) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(build(tx))
            .await
            .map_err(|_| super::unavailable())?;
        rx.await.map_err(|_| crate::error::outcome_unknown())?
    }
}

#[async_trait]
impl AiSessionHandle for ClaudeHandle {
    async fn start_run(&mut self, run: RunStart, sink: EventSink) -> Result<(), Error> {
        self.command(|reply| Command::Start(run, sink, reply)).await
    }

    async fn interrupt(&mut self, run: RunId) -> Result<(), Error> {
        self.command(|reply| Command::Interrupt(run, reply)).await
    }

    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error> {
        self.command(|reply| Command::Decide(resolution, reply))
            .await
    }

    async fn close(&mut self) -> Result<(), Error> {
        if self.task.is_none() {
            return Ok(());
        }
        self.command(Command::Close).await?;
        if let Some(task) = self.task.take() {
            task.await
                .map_err(|error| super::unavailable().with_source(error))??;
        }
        Ok(())
    }
}

impl Drop for ClaudeHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

struct Active {
    run: RunId,
    sink: EventSink,
    input: String,
    retried: bool,
    start_reply: Option<Reply>,
}

struct Actor {
    launch: sc_invoke::LaunchSpec,
    env: sc_invoke::Env,
    model: Option<String>,
    permission: PermissionMode,
    native_id: String,
    resume: bool,
    child: Option<Child>,
    mapper: Option<Mapper>,
    active: Option<Active>,
    busy_after_interrupt: bool,
}

impl Actor {
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<Command>,
        cancel: CancellationToken,
    ) -> Result<(), Error> {
        let result = loop {
            let step = tokio::select! {
                _ = cancel.cancelled() => {
                    self.shutdown(false).await?;
                    return Ok(());
                }
                command = rx.recv() => match command {
                    Some(Command::Close(reply)) => {
                        let result = self.shutdown(false).await;
                        let _ = reply.send(result);
                        return Ok(());
                    }
                    Some(command) => self.command(command).await,
                    None => {
                        self.shutdown(false).await?;
                        return Ok(());
                    }
                },
                value = self.read_child() => self.child_line(value).await,
            };
            if let Err(error) = step {
                break Err(error);
            }
        };
        if result.is_err() {
            let shutdown = self.shutdown(true).await;
            return match shutdown {
                Ok(()) => result,
                Err(error) => Err(error),
            };
        }
        result
    }

    async fn read_child(&mut self) -> Result<Option<Value>, Error> {
        match self.child.as_mut() {
            Some(child) => child.next().await,
            None => std::future::pending().await,
        }
    }

    async fn command(&mut self, command: Command) -> Result<(), Error> {
        match command {
            Command::Start(start, sink, reply) => self.start(start, sink, reply).await,
            Command::Interrupt(run, reply) => self.interrupt(run, reply).await,
            Command::Decide(resolution, reply) => self.decide(resolution, reply).await,
            Command::Close(_) => Ok(()),
        }
    }

    async fn start(&mut self, start: RunStart, sink: EventSink, reply: Reply) -> Result<(), Error> {
        if self.active.is_some() || self.busy_after_interrupt {
            let _ = reply.send(Err(crate::error::command_conflict()));
            return Ok(());
        }
        if let Err(error) = super::check_auth(&self.launch, &self.env).await {
            let _ = reply.send(Err(error));
            return Ok(());
        }
        if self.child.is_none()
            && let Err(error) = self.spawn(false).await
        {
            let _ = reply.send(Err(super::unavailable().with_source(error)));
            return Ok(());
        }
        let line = super::map::user_message(&start.input);
        let result = self
            .child
            .as_mut()
            .ok_or_else(super::unavailable)?
            .send(&line)
            .await;
        if let Err(error) = result {
            let _ = reply.send(Err(crate::error::outcome_unknown().with_source(error)));
            return Ok(());
        }
        self.mapper = Some(Mapper::new(self.permission));
        self.active = Some(Active {
            run: start.run_id,
            sink,
            input: start.input,
            retried: false,
            start_reply: Some(reply),
        });
        Ok(())
    }

    async fn spawn(&mut self, retry_as_new: bool) -> Result<(), Error> {
        let session = if retry_as_new || !self.resume {
            SessionFlag::New(&self.native_id)
        } else {
            SessionFlag::Resume(&self.native_id)
        };
        let mut spec = self.launch.clone();
        spec.args.extend(argv::spawn_args(
            self.model.as_deref(),
            session,
            self.permission,
        ));
        self.child = Some(Child::spawn(&spec, self.env.clone(), CancellationToken::new()).await?);
        self.resume = true;
        Ok(())
    }

    async fn child_line(&mut self, value: Result<Option<Value>, Error>) -> Result<(), Error> {
        match value? {
            Some(value) => self.map_line(&value).await,
            None => {
                if let Some(mut child) = self.child.take() {
                    let _ = child.wait().await?;
                }
                self.busy_after_interrupt = false;
                if let (Some(active), Some(mapper)) = (self.active.take(), self.mapper.take()) {
                    if let Some(reply) = active.start_reply {
                        let _ = reply.send(Err(super::unavailable()));
                    }
                    active
                        .sink
                        .send(BackendEvent::Finished(mapper.exit_without_result()))?;
                }
                Ok(())
            }
        }
    }

    async fn map_line(&mut self, value: &Value) -> Result<(), Error> {
        let Some(mapper) = &mut self.mapper else {
            return Ok(());
        };
        let steps = mapper.line(value);
        for step in steps {
            match step {
                Step::InitAccepted => {
                    if let Some(active) = &mut self.active
                        && let Some(reply) = active.start_reply.take()
                    {
                        let _ = reply.send(Ok(()));
                    }
                }
                Step::InitRejectedVersion(version) => {
                    self.reject_start(version.error("claude")).await?;
                }
                Step::InitRejectedMode => {
                    self.reject_start(super::unavailable()).await?;
                }
                Step::Send(line) => self.send_line(&line).await?,
                Step::RetryAsNew => self.retry().await?,
                Step::Event(event) => {
                    let finished = matches!(event, BackendEvent::Finished(_));
                    let unauthenticated = matches!(
                        &event,
                        BackendEvent::Finished(RunOutcome::Failed { code })
                            if code == &crate::error::CLAUDE_UNAUTHENTICATED
                    );
                    if let Some(active) = &self.active {
                        active.sink.send(event)?;
                    }
                    if finished {
                        self.active = None;
                        self.mapper = None;
                        if unauthenticated {
                            self.terminate_child().await?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    async fn reject_start(&mut self, error: Error) -> Result<(), Error> {
        if let Some(mut active) = self.active.take()
            && let Some(reply) = active.start_reply.take()
        {
            let _ = reply.send(Err(error));
        }
        self.mapper = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.terminate().await;
            let _ = child.wait().await?;
        }
        Ok(())
    }

    async fn send_line(&mut self, line: &str) -> Result<(), Error> {
        if let Some(child) = &mut self.child {
            child.send(line).await
        } else {
            Err(super::unavailable())
        }
    }

    async fn terminate_child(&mut self) -> Result<(), Error> {
        if let Some(mut child) = self.child.take() {
            let terminated = child.terminate().await;
            let waited = child.wait().await;
            terminated?;
            let _ = waited?;
        }
        Ok(())
    }

    async fn retry(&mut self) -> Result<(), Error> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        if active.retried {
            active
                .sink
                .send(BackendEvent::Finished(RunOutcome::Failed {
                    code: crate::error::BACKEND_UNAVAILABLE,
                }))?;
            self.active = None;
            self.mapper = None;
            return Ok(());
        }
        active.retried = true;
        let input = active.input.clone();
        if let Some(mut child) = self.child.take() {
            let _ = child.wait().await?;
        }
        self.mapper = Some(Mapper::new(self.permission));
        self.spawn(true).await?;
        self.send_line(&super::map::user_message(&input)).await
    }

    async fn interrupt(&mut self, run: RunId, reply: Reply) -> Result<(), Error> {
        let matches = self.active.as_ref().is_some_and(|active| active.run == run);
        if !matches {
            let _ = reply.send(Ok(()));
            return Ok(());
        }
        let pending = if let Some(mapper) = &mut self.mapper {
            let pending = mapper.drain_deny();
            mapper.mark_interrupted();
            pending
        } else {
            Vec::new()
        };
        for line in pending {
            self.send_line(&line).await?;
        }
        if let Some(child) = &mut self.child {
            child.terminate().await?;
        }
        if let Some(active) = self.active.take() {
            active
                .sink
                .send(BackendEvent::Finished(RunOutcome::Interrupted))?;
        }
        self.busy_after_interrupt = self.child.is_some();
        let _ = reply.send(Ok(()));
        Ok(())
    }

    async fn decide(&mut self, resolution: ApprovalResolution, reply: Reply) -> Result<(), Error> {
        let line = self
            .mapper
            .as_mut()
            .and_then(|mapper| mapper.decide(&resolution));
        if let Some(line) = line {
            self.send_line(&line).await?;
        }
        let _ = reply.send(Ok(()));
        Ok(())
    }

    async fn shutdown(&mut self, terminate: bool) -> Result<(), Error> {
        if let Some(mapper) = &mut self.mapper {
            for line in mapper.drain_deny() {
                if let Some(child) = &mut self.child {
                    let _ = child.send(&line).await;
                }
            }
        }
        if let Some(mut active) = self.active.take() {
            if let Some(reply) = active.start_reply.take() {
                let _ = reply.send(Err(crate::error::outcome_unknown()));
            }
            let _ = active
                .sink
                .send(BackendEvent::Finished(RunOutcome::Unknown));
        }
        if let Some(mut child) = self.child.take() {
            let terminated = if terminate {
                child.terminate().await
            } else {
                Ok(())
            };
            let waited = child.wait().await;
            terminated?;
            let _ = waited?;
        }
        self.mapper = None;
        Ok(())
    }
}
