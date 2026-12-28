//! Desktop bridge errors. [REQ-DSK-0001, REQ-DSK-0002, REQ-DSK-0006]

sc_error::error_codes! {
    classes {
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
    }
    pub enum DesktopError;
    HOST_FAILED(detail) wire "DESKTOP.HOST_FAILED"
        => UNAVAILABLE, Error, "{detail}", "Inspect the host failure and correct its cause before retrying.";
    OUTCOME_UNKNOWN wire "DESKTOP.OUTCOME_UNKNOWN"
        => UNAVAILABLE, Error, "the operation may have completed before the request timed out",
           "Verify the operation's result before retrying.";
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    // REQ-RUN-0714: the committed list covers the declared catalog exactly.
    #[test]
    fn documented_codes_match_the_catalog() {
        let document = include_str!("../../../docs/sc-runtime-desktop/errors.md");
        let listed: BTreeSet<_> = document
            .lines()
            .filter_map(|line| {
                line.strip_prefix("| `")
                    .and_then(|row| row.split('`').next())
            })
            .collect();
        let declared: BTreeSet<_> = ALL.iter().map(|code| code.wire()).collect();
        assert_eq!(listed, declared);
    }

    // REQ-DSK-0002: callers can identify desktop failures and recover safely.
    #[test]
    fn host_failure_has_a_typed_code_and_recovery_hint() {
        let error = host_failed("host stopped before binding");
        assert_eq!(error.code(), HOST_FAILED);
        assert_eq!(error.class(), UNAVAILABLE);
        assert_eq!(error.message(), "host stopped before binding");
        assert_eq!(
            error.fields().hints,
            ["Inspect the host failure and correct its cause before retrying."]
        );
        assert!(matches!(
            DesktopError::of(&error),
            Some(DesktopError::HostFailed { .. })
        ));
    }
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
