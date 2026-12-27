//! Source attachment and startup context. [REQ-RT-0007, REQ-RT-0033, D69]

use crate::codes;
pub(crate) use crate::codes::RuntimeError;
use sc_error::Error;

pub(crate) enum TransportStep {
    Instance,
    Endpoint,
    Bind,
}

impl RuntimeError<'_> {
    pub(crate) fn stores_failed(source: Error) -> Error {
        codes::stores_failed().with_source(source)
    }

    pub(crate) fn ui_dir_relative(dir: &std::path::Path) -> Error {
        codes::ui_dir_relative(dir.display()).with_field("path", dir)
    }

    pub(crate) fn host_entry_invalid(host: &str) -> Error {
        codes::host_entry_invalid(host).with_field("host", host)
    }

    pub(crate) fn lock_held() -> Error {
        codes::lock_held()
    }

    pub(crate) fn instance_failed(source: std::io::Error) -> Error {
        codes::instance_failed().with_source(source)
    }

    pub(crate) fn instance_failed_at(
        operation: &str,
        path: &std::path::Path,
        source: std::io::Error,
    ) -> Error {
        Self::instance_failed(source)
            .with_field("operation", operation)
            .with_field("path", path)
    }

    pub(crate) fn from_transport(step: TransportStep, source: Error) -> Error {
        let error = match step {
            TransportStep::Instance => codes::instance_failed(),
            TransportStep::Endpoint => codes::endpoint_failed(),
            TransportStep::Bind => codes::bind_failed(),
        };
        error.with_source(source)
    }

    pub(crate) fn serve_failed(detail: impl std::fmt::Display) -> Error {
        codes::serve_failed(detail)
    }

    pub(crate) fn serve_failed_io(source: std::io::Error) -> Error {
        Self::serve_failed(source.to_string()).with_source(source)
    }

    #[cfg(feature = "test-util")]
    pub(crate) fn serve_failed_error(source: Error) -> Error {
        Self::serve_failed(source.message()).with_source(source)
    }

    pub(crate) fn route_conflict(path: impl std::fmt::Display) -> Error {
        let path = path.to_string();
        codes::route_conflict(&path).with_field("path", path)
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
