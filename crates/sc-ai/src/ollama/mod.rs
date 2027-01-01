//! Native Ollama chat streaming. The application supplies completed history.
mod wire;

use crate::{
    AiAdapter, AiSessionHandle, ApprovalResolution, BackendEvent, Capabilities, EventSink, Opened,
    Profile, RunId, RunOutcome, RunStart, SessionBinding,
};
use async_trait::async_trait;
use sc_error::Error;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Ollama backend. Several profiles may select different models on this endpoint.
#[derive(Clone)]
pub struct OllamaAdapter {
    client: reqwest::Client,
    endpoint: reqwest::Url,
}

impl OllamaAdapter {
    /// Construct an adapter; `None` selects `http://127.0.0.1:11434`.
    pub fn new(endpoint: Option<&str>) -> Result<Self, Error> {
        let endpoint = reqwest::Url::parse(endpoint.unwrap_or("http://127.0.0.1:11434"))
            .map_err(|error| unavailable().with_source(error))?;
        if !matches!(endpoint.scheme(), "http" | "https") || endpoint.host_str().is_none() {
            return Err(unavailable());
        }
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| unavailable().with_source(error))?;
        Ok(Self { client, endpoint })
    }

    fn url(&self, path: &str) -> Result<reqwest::Url, Error> {
        self.endpoint
            .join(path)
            .map_err(|error| unavailable().with_source(error))
    }
}

fn unavailable() -> Error {
    crate::error::backend_unavailable("ollama")
}

fn model(profile: &Profile) -> Result<&str, Error> {
    profile
        .model
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| crate::error::model_missing(""))
}

#[async_trait]
impl AiAdapter for OllamaAdapter {
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error> {
        model(profile).map(|_| ())
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stop: true,
            approvals: false,
        }
    }

    async fn check(&self, profile: &Profile, _: &sc_invoke::Env) -> Result<(), Error> {
        let model = model(profile)?;
        let response = self
            .client
            .post(self.url("/api/show")?)
            .timeout(CHECK_TIMEOUT)
            .json(&serde_json::json!({"model": model}))
            .send()
            .await
            .map_err(|error| unavailable().with_source(error))?;
        response.error_for_status().map(|_| ()).map_err(|error| {
            if error.status() == Some(reqwest::StatusCode::NOT_FOUND) {
                crate::error::model_missing(model).with_source(error)
            } else {
                unavailable().with_source(error)
            }
        })
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.check(&binding.profile, binding.env.expose()).await?;
        Ok(Opened {
            native_ref: None,
            handle: Box::new(Handle {
                adapter: self.clone(),
                model: model(&binding.profile)?.to_owned(),
                active: None,
            }),
        })
    }
}

struct Active {
    id: RunId,
    finished: Arc<AtomicBool>,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

struct Handle {
    adapter: OllamaAdapter,
    model: String,
    active: Option<Active>,
}

#[async_trait]
impl AiSessionHandle for Handle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        if self
            .active
            .as_ref()
            .is_some_and(|run| !run.finished.load(Ordering::Acquire))
        {
            return Err(crate::error::command_conflict());
        }
        if let Some(previous) = self.active.take() {
            previous
                .task
                .await
                .map_err(|error| unavailable().with_source(error))?;
        }
        let id = start.run_id;
        let request = wire::ChatRequest::new(self.model.clone(), start);
        let adapter = self.adapter.clone();
        let cancel = CancellationToken::new();
        let signal = cancel.clone();
        let finished = Arc::new(AtomicBool::new(false));
        let done = finished.clone();
        let task = tokio::spawn(async move {
            let result = tokio::select! {
                biased;
                _ = signal.cancelled() => RunOutcome::Interrupted,
                result = wire::chat(&adapter, request, &sink) => match result {
                    Ok(()) => RunOutcome::Completed,
                    Err(error) => RunOutcome::Failed { code: error.code() },
                },
            };
            // Publish admission readiness before the terminal event: its receiver
            // may admit the next turn before this task has returned.
            done.store(true, Ordering::Release);
            // The sink is bounded and nonblocking. On backpressure, dropping it
            // closes the stream; the service records an unknown outcome.
            let _ = sink.send(BackendEvent::Finished(result));
        });
        self.active = Some(Active {
            id,
            finished,
            cancel,
            task,
        });
        Ok(())
    }

    async fn interrupt(&mut self, run_id: RunId) -> Result<(), Error> {
        if self.active.as_ref().is_some_and(|run| run.id == run_id) {
            self.close().await?;
        }
        Ok(())
    }

    async fn decide(&mut self, _: ApprovalResolution) -> Result<(), Error> {
        Err(crate::error::command_conflict())
    }

    async fn close(&mut self) -> Result<(), Error> {
        if let Some(run) = self.active.take() {
            run.cancel.cancel();
            run.task
                .await
                .map_err(|error| unavailable().with_source(error))?;
        }
        Ok(())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if let Some(run) = &self.active {
            run.cancel.cancel();
        }
    }
}

#[cfg(test)]
#[path = "../../tests/ollama/mod.rs"]
pub(crate) mod tests;
