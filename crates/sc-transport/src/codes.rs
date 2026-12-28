//! Transport error declarations. [ADR-TRN-0001, REQ-TRN-0006, REQ-TRN-0018]

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum TransportError;
    INVALID_NAME(name, detail) wire "APP.INVALID_NAME"
        => INVALID_INPUT, Error, "{name}: {detail}", "Use 1 to 64 bytes of ASCII letters, digits, '-', and '_'.";
    INVALID_ENDPOINT(detail) wire "TRANSPORT.INVALID_ENDPOINT"
        => INVALID_INPUT, Error, "Invalid endpoint: {detail}", "Use uds:<path> or tcp:<socket-addr>.";
    MISSING_TCP_PORT(detail) wire "TRANSPORT.MISSING_TCP_PORT"
        => INVALID_INPUT, Error, "{detail}", "set TransportConfig::tcp_port or pass a tcp: endpoint override; this crate has no default port";
    INSTANCE_ROOT_UNAVAILABLE(detail) wire "TRANSPORT.INSTANCE_ROOT_UNAVAILABLE"
        => INVALID_INPUT, Error, "{detail}", "Set XDG_RUNTIME_DIR or HOME on Unix, LOCALAPPDATA on Windows, or pass TransportConfig::instance_root.";
    DAEMON_NOT_RUNNING(endpoint) wire "DAEMON.NOT_RUNNING"
        => UNAVAILABLE, Error, "No listener is accepting connections on {endpoint}.", "Check that a listener is accepting connections on the endpoint. This crate only reports the failure.";
    RESPONSE_DECODE(status: u32, body_preview) wire "TRANSPORT.RESPONSE_DECODE"
        => INTERNAL, Error, "HTTP {status} response could not be decoded: {body_preview}", "Compare the HTTP status, the decode cause, and body_preview with the requested type.";
    TIMED_OUT(endpoint) wire "TRANSPORT.TIMED_OUT"
        => UNAVAILABLE, Error, "Request to {endpoint} timed out.", "Check whether the operation completed before retrying. The request timeout is configurable; the connect timeout uses the default policy.";
    REQUEST(endpoint) wire "TRANSPORT.REQUEST"
        => UNAVAILABLE, Error, "Request to {endpoint} failed.", "Correct the endpoint. This failure is not a down daemon.";
    BIND(endpoint) wire "TRANSPORT.BIND"
        => UNAVAILABLE, Error, "Binding {endpoint} failed.", "Free the address or create the parent directory. This crate does not create it.";
    ENDPOINT_BUSY(endpoint) wire "TRANSPORT.ENDPOINT_BUSY"
        => CONFLICT, Error, "Endpoint {endpoint} is busy.", "Leave the existing socket in place. Another listener holds the endpoint lock.";
    NOT_A_SOCKET(endpoint) wire "TRANSPORT.NOT_A_SOCKET"
        => INVALID_INPUT, Error, "Endpoint {endpoint} is not a socket.", "Choose a socket path. The existing path was left unchanged.";
    UNSUPPORTED_ENDPOINT(endpoint) wire "TRANSPORT.UNSUPPORTED_ENDPOINT"
        => INVALID_INPUT, Error, "This platform cannot bind {endpoint}.", "Use a tcp: endpoint. Unix domain sockets are not available on this platform.";
}

impl Eq for TransportError<'_> {}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
