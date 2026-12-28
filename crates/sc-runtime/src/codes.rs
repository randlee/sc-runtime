//! Runtime failure inventory. [REQ-RT-0007, D13, D28, D53]

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum RuntimeError;
    LOCK_HELD wire "RUNTIME.LOCK_HELD" => CONFLICT, Error,
        "a daemon already holds the instance lock",
        "stop the other daemon for this instance root, or choose a different instance root";
    STORES_FAILED wire "RUNTIME.STORES_FAILED" => INTERNAL, Error,
        "the application's stores could not be opened", "Inspect the store error source and correct it before retrying.";
    INSTANCE_FAILED wire "RUNTIME.INSTANCE_FAILED" => UNAVAILABLE, Error,
        "the instance root could not be prepared", "pass a directory the process can create as TransportConfig::instance_root";
    ENDPOINT_FAILED wire "RUNTIME.ENDPOINT_FAILED" => INVALID_INPUT, Error,
        "the endpoint could not be resolved", "Inspect the transport error source and correct the endpoint configuration.";
    BIND_FAILED wire "RUNTIME.BIND_FAILED" => UNAVAILABLE, Error,
        "the listener could not be bound", "Inspect the transport error source and free the address or correct its parent directory.";
    SERVE_FAILED(detail) wire "RUNTIME.SERVE_FAILED" => INTERNAL, Error,
        "serving the router failed: {detail}", "read the cause and start the daemon again";
    ROUTE_CONFLICT(path) wire "RUNTIME.ROUTE_CONFLICT" => CONFLICT, Error,
        "the project router already defines reserved path {path}", "remove {path} from the project router";
    UI_DIR_RELATIVE(path) wire "RUNTIME.UI_DIR_RELATIVE" => INVALID_INPUT, Error,
        "the UI directory is relative: {path}", "resolve ui_dir to an absolute path";
    HOST_ENTRY_INVALID(host) wire "RUNTIME.HOST_ENTRY_INVALID" => INVALID_INPUT, Error,
        "a Host allow-list entry is invalid: {host}", "use host or host:port with bracketed IPv6 literals";
    HOST_REJECTED wire "RUNTIME.HOST_REJECTED" => INVALID_INPUT, Error,
        "Host is not allowed", "Correct the request Host header.";
    REQUEST_TIMEOUT wire "RUNTIME.REQUEST_TIMEOUT" => UNAVAILABLE, Error,
        "the handler exceeded its time limit", "completion may be unknown; reconcile the operation outcome before considering a replay";
    DRAIN_TIMEOUT wire "RUNTIME.DRAIN_TIMEOUT" => UNAVAILABLE, Error,
        "shutdown finished waiting for this request", "completion may be unknown; after serving resumes, reconcile the operation outcome before considering a replay";
}

// All parameters are strings; sources live on the shared error, not this view.
impl Eq for RuntimeError<'_> {}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
