//! HTTP status mapping and sc-error/1 response bodies (wave-1 prototype P1).

use sc_error::{Class, Error, standard};

mod document;
pub use document::ErrorDocument;

/// A caller-supplied class -> HTTP status table.
pub type StatusTable = [(Class, u16)];

/// Default table: exactly these four rows.
pub const DEFAULT_STATUS: &StatusTable = &[
    (standard::ARGUMENT, 400),
    (standard::USAGE, 400),
    (standard::IO, 500),
    (standard::INTERNAL, 500),
];

/// Status for a class name; a class missing from `table` gives 500.
#[must_use]
pub fn status_for_class(class: &str, table: &StatusTable) -> u16 {
    table
        .iter()
        .find(|(candidate, _)| candidate.name() == class)
        .map_or(500, |(_, status)| *status)
}

/// Status for an error; a class missing from `table` gives 500.
#[must_use]
pub fn status(error: &Error, table: &StatusTable) -> u16 {
    status_for_class(error.class().name(), table)
}

/// A rendered error response: status plus the sc-error/1 body.
#[must_use]
pub fn response(error: &Error, table: &StatusTable) -> http::Response<String> {
    let mut response = http::Response::new(error.to_json());
    *response.status_mut() = http::StatusCode::from_u16(status(error, table))
        .unwrap_or(http::StatusCode::INTERNAL_SERVER_ERROR);
    response.headers_mut().insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("application/json"),
    );
    response
}

/// Local wrapper (orphan rule) carrying the error and its table.
#[cfg(feature = "axum")]
pub struct HttpError {
    pub error: Error,
    pub table: &'static StatusTable,
}

#[cfg(feature = "axum")]
impl HttpError {
    #[must_use]
    pub fn new(error: Error) -> Self {
        Self::with_table(error, DEFAULT_STATUS)
    }
    #[must_use]
    pub fn with_table(error: Error, table: &'static StatusTable) -> Self {
        Self { error, table }
    }
}

#[cfg(feature = "axum")]
impl From<Error> for HttpError {
    fn from(error: Error) -> Self {
        Self::new(error)
    }
}

#[cfg(feature = "axum")]
impl axum::response::IntoResponse for HttpError {
    fn into_response(self) -> axum::response::Response {
        let (parts, body) = response(&self.error, self.table).into_parts();
        axum::response::Response::from_parts(parts, axum::body::Body::from(body))
    }
}
