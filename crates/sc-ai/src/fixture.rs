//! Deterministic scripted adapter for tests and fixture mode (ANC-001 review, AI-03..AI-09).

use async_trait::async_trait;
use sc_error::Error;

use crate::{
    adapter::{
        AiAdapter, AiSessionHandle, ApprovalResolution, BackendEvent, EventSink, Opened,
        RunOutcome, RunStart, SessionBinding,
    },
    model::{Capabilities, RunId},
};

/// Replays one fixed script for every run.
#[derive(Clone, Debug, Default)]
pub struct FixtureAdapter {
    script: Vec<BackendEvent>,
}

impl FixtureAdapter {
    /// Creates an adapter whose every run emits `script`; end it with `Finished`.
    pub fn new(script: Vec<BackendEvent>) -> Self {
        Self { script }
    }
}

#[async_trait]
impl AiAdapter for FixtureAdapter {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            streaming_text: true,
            tools: true,
            approvals: true,
            interrupt: true,
            native_resume: false,
        }
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        Ok(Opened {
            capabilities: self.capabilities(),
            native_ref: binding.native_ref,
            handle: Box::new(FixtureHandle {
                script: self.script.clone(),
                sink: None,
            }),
        })
    }
}

struct FixtureHandle {
    script: Vec<BackendEvent>,
    sink: Option<EventSink>,
}

#[async_trait]
impl AiSessionHandle for FixtureHandle {
    async fn start_run(&mut self, _start: RunStart, sink: EventSink) -> Result<(), Error> {
        for event in &self.script {
            sink.send(event.clone())?;
        }
        self.sink = Some(sink);
        Ok(())
    }

    async fn interrupt(&mut self, _run_id: RunId) -> Result<(), Error> {
        match &self.sink {
            Some(sink) => sink.send(BackendEvent::Finished(RunOutcome::Interrupted)),
            None => Ok(()),
        }
    }

    async fn decide(&mut self, _resolution: ApprovalResolution) -> Result<(), Error> {
        Ok(())
    }

    async fn close(&mut self) -> Result<(), Error> {
        self.sink = None;
        Ok(())
    }
}
