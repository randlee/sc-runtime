//! Core inventory contract, independent of the Python binding and format features.

use std::collections::BTreeSet;

use sc_config::{ConfigError, Source};

#[test]
fn every_kind_names_its_error_and_occurs_once_in_the_inventory() {
    // These are diagnostic values, not claims that loading reaches every failure.
    let cases = [
        (
            "MissingDefault",
            ConfigError::MissingDefault {
                path: "missing.json".into(),
            },
        ),
        (
            "Read",
            ConfigError::Read {
                path: "input.json".into(),
                source: std::io::Error::other("denied"),
            },
        ),
        (
            "Parse",
            ConfigError::Parse {
                path: "input.json".into(),
                line: 1,
                column: 2,
                message: "invalid".into(),
            },
        ),
        (
            "AmbiguousFile",
            ConfigError::AmbiguousFile {
                paths: vec!["a.json".into(), "a.yaml".into()],
            },
        ),
        (
            "UnsupportedFormat",
            ConfigError::UnsupportedFormat {
                path: "a.yaml".into(),
                extension: "yaml".into(),
                feature: "yaml",
            },
        ),
        (
            "Override",
            ConfigError::Override {
                variable: "APP_A".into(),
            },
        ),
        (
            "Deserialize",
            ConfigError::Deserialize {
                message: "type mismatch".into(),
                files: vec![],
                variables: vec![],
            },
        ),
        ("InvalidName", ConfigError::InvalidName { name: "".into() }),
        (
            "NonUnicode",
            ConfigError::NonUnicode {
                variable: "APP_A".into(),
            },
        ),
        (
            "UnknownKey",
            ConfigError::UnknownKey {
                path: "a.json".into(),
                key: "x".into(),
            },
        ),
        (
            "SourceFailed",
            ConfigError::SourceFailed {
                origin: Source::custom("test", "inventory"),
                message: "failed".into(),
            },
        ),
    ];
    for (expected, error) in &cases {
        assert_eq!(error.kind(), *expected);
    }
    let expected: BTreeSet<_> = cases.iter().map(|(kind, _)| *kind).collect();
    let actual: BTreeSet<_> = ConfigError::KINDS.iter().copied().collect();
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), ConfigError::KINDS.len(), "duplicate kind");
}
