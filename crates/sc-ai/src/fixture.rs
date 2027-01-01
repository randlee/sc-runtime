//! Controlled backend for deterministic operation tests; absent from production builds.
use crate::{
    Profile,
    adapter::*,
    model::{Capabilities, RunId, SessionId},
};
use async_trait::async_trait;
use sc_error::Error;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone, Debug, Default)]
pub struct FixtureAdapter {
    script: Arc<Vec<BackendEvent>>,
    trace: Arc<Mutex<Trace>>,
    unavailable: bool,
}
#[derive(Debug, Default)]
struct Trace {
    bindings: Vec<SessionBinding>,
    starts: Vec<RunStart>,
    decisions: Vec<ApprovalResolution>,
    interrupts: Vec<RunId>,
    sinks: HashMap<SessionId, EventSink>,
}
fn locked(trace: &Mutex<Trace>) -> MutexGuard<'_, Trace> {
    trace
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
impl FixtureAdapter {
    pub fn new(script: Vec<BackendEvent>) -> Self {
        Self {
            script: Arc::new(script),
            ..Self::default()
        }
    }
    pub fn unavailable(mut self) -> Self {
        self.unavailable = true;
        self
    }
    pub fn emit(&self, event: BackendEvent) -> Result<(), Error> {
        let trace = locked(&self.trace);
        let id = trace
            .bindings
            .last()
            .ok_or_else(|| crate::error::backend_unavailable("fixture event receiver"))?
            .session_id;
        trace
            .sinks
            .get(&id)
            .ok_or_else(|| crate::error::backend_unavailable("fixture event receiver"))?
            .send(event)
    }
    pub fn emit_for(&self, id: SessionId, event: BackendEvent) -> Result<(), Error> {
        locked(&self.trace)
            .sinks
            .get(&id)
            .ok_or_else(|| crate::error::backend_unavailable("fixture event receiver"))?
            .send(event)
    }
    pub fn bindings(&self) -> Vec<SessionBinding> {
        locked(&self.trace).bindings.clone()
    }
    pub fn starts(&self) -> Vec<RunStart> {
        locked(&self.trace).starts.clone()
    }
    pub fn decisions(&self) -> Vec<ApprovalResolution> {
        locked(&self.trace).decisions.clone()
    }
    pub fn interrupts(&self) -> Vec<RunId> {
        locked(&self.trace).interrupts.clone()
    }
}
#[async_trait]
impl AiAdapter for FixtureAdapter {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stop: true,
            approvals: true,
        }
    }
    async fn check(&self, _: &Profile, _: &sc_invoke::Env) -> Result<(), Error> {
        if self.unavailable {
            Err(crate::error::backend_unavailable("fixture"))
        } else {
            Ok(())
        }
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.check(&binding.profile, binding.env.expose()).await?;
        let native_ref = binding.native_ref.clone();
        let session_id = binding.session_id;
        locked(&self.trace).bindings.push(binding);
        Ok(Opened {
            native_ref,
            handle: Box::new(FixtureHandle {
                script: Arc::clone(&self.script),
                trace: Arc::clone(&self.trace),
                session_id,
                sink: None,
            }),
        })
    }
}
struct FixtureHandle {
    script: Arc<Vec<BackendEvent>>,
    trace: Arc<Mutex<Trace>>,
    session_id: SessionId,
    sink: Option<EventSink>,
}
#[async_trait]
impl AiSessionHandle for FixtureHandle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        {
            let mut trace = locked(&self.trace);
            trace.starts.push(start);
            trace.sinks.insert(self.session_id, sink.clone());
        }
        self.sink = Some(sink.clone());
        for event in self.script.iter() {
            sink.send(event.clone())?;
        }
        Ok(())
    }
    async fn interrupt(&mut self, run_id: RunId) -> Result<(), Error> {
        locked(&self.trace).interrupts.push(run_id);
        self.sink
            .as_ref()
            .ok_or_else(|| crate::error::backend_unavailable("fixture event receiver"))?
            .send(BackendEvent::Finished(RunOutcome::Interrupted))
    }
    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error> {
        locked(&self.trace).decisions.push(resolution);
        Ok(())
    }
    async fn close(&mut self) -> Result<(), Error> {
        locked(&self.trace).sinks.remove(&self.session_id);
        self.sink = None;
        Ok(())
    }
}
