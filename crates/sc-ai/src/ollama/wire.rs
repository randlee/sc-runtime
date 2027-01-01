use super::{OllamaAdapter, unavailable};
use crate::{BackendEvent, EventSink, MAX_TEXT_BYTES, Message, Role, RunStart};
use futures::StreamExt;
use sc_error::Error;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub(super) struct ChatRequest {
    model: String,
    messages: Vec<NativeMessage>,
    stream: bool,
}

#[derive(Serialize)]
struct NativeMessage {
    role: Role,
    content: String,
}

impl ChatRequest {
    pub(super) fn new(model: String, start: RunStart) -> Self {
        let messages = start
            .history
            .into_iter()
            .chain(std::iter::once(Message {
                role: Role::User,
                text: start.input,
            }))
            .map(|message| NativeMessage {
                role: message.role,
                content: message.text,
            })
            .collect();
        Self {
            model,
            messages,
            stream: true,
        }
    }
}

#[derive(Deserialize)]
struct Record {
    #[serde(default)]
    message: Option<Delta>,
    #[serde(default)]
    done: bool,
    error: Option<String>,
}
#[derive(Deserialize)]
struct Delta {
    #[serde(default)]
    content: String,
}

#[derive(Default)]
pub(super) struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub(super) fn push(&mut self, bytes: &[u8], sink: &EventSink) -> Result<bool, Error> {
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            if self.pending.len().saturating_add(part.len()) > 2 * MAX_TEXT_BYTES {
                return Err(unavailable());
            }
            self.pending.extend_from_slice(part);
            if part.last() == Some(&b'\n') {
                let line = std::mem::take(&mut self.pending);
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                if Self::record(&line, sink)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn eof(self, sink: &EventSink) -> Result<(), Error> {
        if !self.pending.is_empty() && Self::record(&self.pending, sink)? {
            return Ok(());
        }
        Err(crate::error::outcome_unknown())
    }

    fn record(line: &[u8], sink: &EventSink) -> Result<bool, Error> {
        let record: Record =
            serde_json::from_slice(line).map_err(|error| unavailable().with_source(error))?;
        if let Some(error) = record.error {
            return Err(unavailable().with_field("backend_error", error));
        }
        if let Some(message) = record.message
            && !message.content.is_empty()
        {
            sink.send(BackendEvent::TextDelta {
                text: message.content,
            })?;
        }
        Ok(record.done)
    }
}

pub(super) async fn chat(
    adapter: &OllamaAdapter,
    request: ChatRequest,
    sink: &EventSink,
) -> Result<(), Error> {
    let response = adapter
        .client
        .post(adapter.url("/api/chat")?)
        .json(&request)
        .send()
        .await
        .map_err(|error| unavailable().with_source(error))?;
    let response = response
        .error_for_status()
        .map_err(|error| unavailable().with_source(error))?;
    let mut stream = response.bytes_stream();
    let mut decoder = Decoder::default();
    while let Some(chunk) = stream.next().await {
        if decoder.push(
            &chunk.map_err(|error| unavailable().with_source(error))?,
            sink,
        )? {
            return Ok(());
        }
    }
    decoder.eof(sink)
}
