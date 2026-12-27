use std::error::Error as _;

use super::{TransportCause, TransportError};
use crate::{Endpoint, codes};

// ADR-TRN-0001, REQ-TRN-0006/0018: all failures use one catalog and shared error value.
#[test]
fn every_code_keeps_its_facts_source_and_recovery_hint() {
    let endpoint = "tcp:127.0.0.1:9";
    let source = |error: sc_error::Error, text: &str| error.with_source(TransportCause::new(text));
    let cases = [
        (
            TransportError::invalid_name("bad name", "bad name detail"),
            codes::INVALID_NAME,
            None,
        ),
        (
            TransportError::invalid_endpoint("bad source", "bad endpoint detail"),
            codes::INVALID_ENDPOINT,
            Some("bad endpoint detail"),
        ),
        (
            TransportError::missing_tcp_port(),
            codes::MISSING_TCP_PORT,
            None,
        ),
        (
            TransportError::instance_root("missing root"),
            codes::INSTANCE_ROOT_UNAVAILABLE,
            None,
        ),
        (
            source(codes::daemon_not_running(endpoint), "down"),
            codes::DAEMON_NOT_RUNNING,
            Some("down"),
        ),
        (
            TransportError::response_decode(500, "decode", "preview"),
            codes::RESPONSE_DECODE,
            Some("decode"),
        ),
        (
            source(codes::timed_out(endpoint), "timeout"),
            codes::TIMED_OUT,
            Some("timeout"),
        ),
        (
            source(codes::request(endpoint), "request"),
            codes::REQUEST,
            Some("request"),
        ),
        (
            source(codes::bind(endpoint), "bind"),
            codes::BIND,
            Some("bind"),
        ),
        (
            source(codes::endpoint_busy(endpoint), "busy"),
            codes::ENDPOINT_BUSY,
            Some("busy"),
        ),
        (
            source(codes::not_a_socket(endpoint), "not socket"),
            codes::NOT_A_SOCKET,
            Some("not socket"),
        ),
        (
            source(codes::unsupported_endpoint(endpoint), "unsupported"),
            codes::UNSUPPORTED_ENDPOINT,
            Some("unsupported"),
        ),
    ];
    for (error, code, cause) in cases {
        assert_eq!(error.code(), code);
        assert!(TransportError::of(&error).is_some());
        assert_eq!(error.source().map(ToString::to_string).as_deref(), cause);
        let fields = error.fields();
        assert!(!fields.message.is_empty());
        assert!(!fields.hints.is_empty());
        for hint in fields.hints {
            assert!(!hint.is_empty());
            assert!(!hint.contains("daemon start"));
            assert!(!hint.contains("suggested_action"));
        }
        assert_eq!(error.to_string(), fields.message);
    }
    assert_eq!(codes::ALL.len(), 12);
    assert!(sc_error::duplicate_wires(&[codes::ALL]).is_empty());
}

// REQ-TRN-0006/0019, D68: match generated values; source stays outside the variant.
#[test]
fn daemon_not_running_keeps_endpoint_and_typed_source() {
    let endpoint = Endpoint::Uds("daemon.sock".into());
    let error = TransportError::daemon_not_running(endpoint.clone(), "connection refused");
    assert_eq!(error.code(), codes::DAEMON_NOT_RUNNING);
    assert_eq!(
        TransportError::of(&error),
        Some(TransportError::DaemonNotRunning {
            endpoint: &endpoint.to_string(),
        })
    );
    let cause = error
        .source()
        .unwrap()
        .downcast_ref::<TransportCause>()
        .unwrap();
    assert_eq!(cause.as_str(), "connection refused");
    assert!(!format!("{error:?}").contains("suggested_action"));
    assert!(
        error
            .fields()
            .hints
            .iter()
            .any(|hint| hint.contains("listener"))
    );
}

// REQ-TRN-0018: status/preview are plain values, decode cause is the shared source.
#[test]
fn response_decode_retains_status_preview_and_source() {
    for preview in ["preview", ""] {
        let error = TransportError::response_decode(404, "decode", preview);
        assert_eq!(
            TransportError::of(&error),
            Some(TransportError::ResponseDecode {
                status: 404,
                body_preview: preview,
            })
        );
        assert_eq!(error.source().unwrap().to_string(), "decode");
        let doc: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();
        assert_eq!(doc["details"]["status"], 404);
        let expected = if preview.is_empty() {
            "http 404: decode"
        } else {
            "http 404: decode: preview"
        };
        assert_eq!(crate::cause_text(&error), expected);
    }
}

// REQ-TRN-0001..0005: rejected values and platform recovery remain inspectable.
#[test]
fn empty_validation_subjects_and_environment_recovery_remain_available() {
    let invalid = TransportError::invalid_name("", "empty");
    assert_eq!(
        TransportError::of(&invalid),
        Some(TransportError::InvalidName {
            name: "",
            detail: "empty"
        })
    );
    assert_eq!(invalid.to_string(), ": empty");
    assert!(
        invalid
            .fields()
            .hints
            .iter()
            .any(|hint| hint.contains("ASCII"))
    );
    let endpoint = TransportError::invalid_endpoint("", "empty");
    assert_eq!(
        TransportError::of(&endpoint),
        Some(TransportError::InvalidEndpoint { detail: "empty" })
    );
    assert!(
        endpoint
            .fields()
            .hints
            .iter()
            .any(|hint| hint.contains("uds:"))
    );
    let root = TransportError::instance_root("missing");
    let hints = root.fields().hints.join(" ");
    assert!(hints.contains("XDG_RUNTIME_DIR"));
    assert!(hints.contains("LOCALAPPDATA"));
}

// REQ-TRN-0005: Windows' missing-port failure still names the configuration action.
#[test]
fn missing_tcp_port_explains_recovery_without_a_source() {
    let error = TransportError::missing_tcp_port();
    assert_eq!(error.code(), codes::MISSING_TCP_PORT);
    assert!(error.to_string().contains("tcp_port"));
    assert_eq!(
        error.fields().hints,
        [crate::constants::MISSING_TCP_PORT_DETAIL]
    );
    assert!(error.source().is_none());
}

// NFR-TRN-0004: unrelated shared failures are not forged into a transport variant.
#[test]
fn unrelated_error_does_not_match_the_transport_enum() {
    assert_eq!(
        TransportError::of(&sc_error::Error::internal("other")),
        None
    );
}

// REQ-RUN-0714, D16: the published list follows the real declared catalog.
#[test]
fn error_code_document_lists_the_catalog_exactly() {
    let document = include_str!("../../../docs/sc-transport/errors.md");
    let listed: std::collections::BTreeSet<_> = document
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")
                .and_then(|row| row.split('`').next())
        })
        .collect();
    let declared = codes::ALL.iter().map(|code| code.wire()).collect();
    assert_eq!(listed, declared);
}
