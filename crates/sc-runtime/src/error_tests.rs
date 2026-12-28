use super::RuntimeError;
use crate::codes;
use axum::response::IntoResponse;
use std::error::Error as _;

// REQ-RT-0007/0044, D53: the value view is Eq; the actual Result error is shared.
#[test]
fn errors_and_views_have_the_required_bounds() {
    fn shared<T: std::error::Error + Send + Sync + 'static>() {}
    fn value<T: Clone + PartialEq + Eq>() {}
    shared::<sc_error::Error>();
    value::<RuntimeError<'static>>();
    assert_eq!(
        RuntimeError::of(&codes::lock_held()),
        Some(RuntimeError::LockHeld {})
    );
    assert_eq!(
        RuntimeError::of(&sc_error::Error::internal("foreign")),
        None
    );
}

// REQ-RT-0033: all caller-owned store error data survives in the original source.
#[test]
fn stores_failed_retains_original_code_message_hints_fields_and_source() {
    let original = sc_error::Error::internal("the store did not open")
        .with_hint("check the database path")
        .with_field("path", "/data/store.db")
        .with_source(std::io::Error::other("disk full"));
    let error = codes::stores_failed().with_source(original.clone());
    assert_eq!(error.code(), codes::STORES_FAILED);
    assert_eq!(
        RuntimeError::of(&error),
        Some(RuntimeError::StoresFailed {})
    );
    let source = error
        .source()
        .unwrap()
        .downcast_ref::<sc_error::Error>()
        .unwrap();
    assert_eq!(source.to_json(), original.to_json());
}

// REQ-RT-0007: source identity and OS context remain available without an Eq wrapper.
#[test]
fn io_failures_retain_the_actual_io_source() {
    let error = RuntimeError::serve_failed_io(std::io::Error::new(
        std::io::ErrorKind::ConnectionRefused,
        "listener closed",
    ));
    let source = error
        .source()
        .unwrap()
        .downcast_ref::<std::io::Error>()
        .unwrap();
    assert_eq!(source.kind(), std::io::ErrorKind::ConnectionRefused);
    assert!(error.message().contains("listener closed"));
    assert!(matches!(
        RuntimeError::of(&error),
        Some(RuntimeError::ServeFailed { .. })
    ));
}

#[test]
fn instance_failure_retains_operation_path_and_os_source() {
    let path = std::path::Path::new("/data/daemon.lock");
    let error = RuntimeError::instance_failed_at(
        "open instance lock",
        path,
        std::io::Error::from_raw_os_error(13),
    );
    assert_eq!(
        RuntimeError::of(&error),
        Some(RuntimeError::InstanceFailed {})
    );
    assert!(
        error
            .fields()
            .details
            .contains(&("operation", "open instance lock".into()))
    );
    assert!(error.fields().details.contains(&("path", path.into())));
    assert_eq!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .raw_os_error(),
        Some(13)
    );
}

// REQ-RT-0007: assembly classification adds context and keeps the full transport error.
#[test]
fn transport_sources_keep_the_original_document_even_for_empty_inputs() {
    for original in [
        sc_transport::AppName::new("").unwrap_err(),
        "".parse::<sc_transport::Endpoint>().unwrap_err(),
        "not-an-endpoint"
            .parse::<sc_transport::Endpoint>()
            .unwrap_err(),
    ] {
        for (make_error, variant) in [
            (
                codes::instance_failed as fn() -> sc_error::Error,
                RuntimeError::InstanceFailed {},
            ),
            (
                codes::endpoint_failed as fn() -> sc_error::Error,
                RuntimeError::EndpointFailed {},
            ),
            (
                codes::bind_failed as fn() -> sc_error::Error,
                RuntimeError::BindFailed {},
            ),
        ] {
            let error = make_error().with_source(original.clone());
            assert_eq!(RuntimeError::of(&error), Some(variant));
            let source = error
                .source()
                .unwrap()
                .downcast_ref::<sc_error::Error>()
                .unwrap();
            assert_eq!(source.to_json(), original.to_json());
        }
    }
}

// D13: these classes drive the required 400/503 statuses through sc-command.
#[test]
fn runtime_http_failures_have_the_declared_class_and_wire_document() {
    for (error, class, status) in [
        (codes::host_rejected(), codes::INVALID_INPUT, 400),
        (codes::request_timeout(), codes::UNAVAILABLE, 503),
        (codes::drain_timeout(), codes::UNAVAILABLE, 503),
    ] {
        assert_eq!(error.class(), class);
        assert_eq!(
            sc_command::Envelope::<()>::from(Err(error.clone()))
                .into_response()
                .status()
                .as_u16(),
            status
        );
        let wire: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();
        assert_eq!(wire["schema"], "sc-error/1");
        assert_eq!(wire["code"], error.code().wire());
    }
}

// REQ-RUN-0714, D16: the published inventory must match the one real catalog.
#[test]
fn error_document_lists_the_catalog_exactly() {
    let document = include_str!("../../../docs/sc-runtime/errors.md");
    let listed: std::collections::BTreeSet<_> = document
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")
                .and_then(|row| row.split('`').next())
        })
        .collect();
    assert_eq!(listed, codes::ALL.iter().map(|code| code.wire()).collect());
}

// .44/REQ-RT-0007: structured decode diagnostics survive the shared source chain.
#[test]
fn transport_decode_keeps_status_preview_and_original_cause() {
    let original = sc_transport::codes::response_decode(502, "bad gateway")
        .with_source(std::io::Error::other("invalid JSON"));
    let error = codes::endpoint_failed().with_source(original.clone());
    let source = error
        .source()
        .unwrap()
        .downcast_ref::<sc_error::Error>()
        .unwrap();
    assert_eq!(source.to_json(), original.to_json());
    assert_eq!(
        sc_transport::TransportError::of(source),
        Some(sc_transport::TransportError::ResponseDecode {
            status: 502,
            body_preview: "bad gateway"
        })
    );
    assert_eq!(source.source().unwrap().to_string(), "invalid JSON");
}

#[test]
fn transport_mapping_keeps_differences_in_fields_and_sources() {
    let original = sc_transport::codes::bind("tcp:127.0.0.1:9")
        .with_source(std::io::Error::other("bind refused"));
    let baseline = codes::bind_failed().with_source(original.clone());
    for changed in [
        original.clone().with_field("extra", "different"),
        original.with_source(std::io::Error::other("different source")),
    ] {
        let mapped = codes::bind_failed().with_source(changed);
        assert_eq!(RuntimeError::of(&mapped), RuntimeError::of(&baseline));
        assert_ne!(mapped.to_json(), baseline.to_json());
    }
}
