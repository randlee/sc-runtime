//! HTTP server for client integration tests.

use axum::{
    Router,
    body::Bytes,
    http::StatusCode,
    routing::{get, post},
};
use tokio::net::TcpListener;
#[cfg(unix)]
use tokio::net::UnixListener;

fn routes() -> Router {
    Router::new()
        .route("/echo", post(|body: Bytes| async move { body }))
        .route("/doc", get(|| async { r#"{"name":"fixed"}"# }))
        .route("/bad", get(|| async { "not json" }))
        .route(
            "/missing",
            get(|| async { (StatusCode::NOT_FOUND, r#"{"name":"missing"}"#) }),
        )
}

pub fn spawn_tcp(listener: TcpListener) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        axum::serve(listener, routes())
            .await
            .expect("serve TCP fixture")
    })
}

#[cfg(unix)]
pub fn spawn_unix(listener: UnixListener) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        axum::serve(listener, routes())
            .await
            .expect("serve UDS fixture")
    })
}
