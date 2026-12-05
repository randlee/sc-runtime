//! Canonical rendering for ATM-owned errors.

use crate::error_codes::AtmErrorCode;

/// Renders the sole user-visible error string for an ATM error code.
///
/// Adapters may provide bounded, non-secret detail, but the catalog owns the
/// recovery guidance so no protocol or adapter creates another error shape.
///
/// A code whose guidance is empty renders the detail alone, so a hook's own
/// refusal text is returned verbatim without a `Recovery:` line.
pub(crate) fn render(code: AtmErrorCode, detail: impl Into<String>) -> String {
    let guidance = guidance(code);
    if guidance.is_empty() {
        return detail.into();
    }
    format!("{}\n  Recovery: {}", detail.into(), guidance)
}

pub(crate) const fn guidance(code: AtmErrorCode) -> &'static str {
    guidance_inner(code)
}

const fn guidance_inner(code: AtmErrorCode) -> &'static str {
    if let Some(message) = daemon_guidance(code) {
        return message;
    }
    if let Some(message) = mailbox_guidance(code) {
        return message;
    }
    if let Some(message) = request_guidance(code) {
        return message;
    }

    "Inspect the logged diagnostic context before retrying."
}

const fn daemon_guidance(code: AtmErrorCode) -> Option<&'static str> {
    match code {
        AtmErrorCode::DaemonUnavailable => Some(
            "Ensure atm-daemon binary is installed, then restore the single local daemon to a healthy serving state and retry.",
        ),
        AtmErrorCode::DaemonConnectionSaturated => {
            Some("Wait for the daemon to finish an in-flight request, then retry.")
        }
        _ => None,
    }
}

const fn mailbox_guidance(code: AtmErrorCode) -> Option<&'static str> {
    match code {
        AtmErrorCode::MailboxReadFailed
        | AtmErrorCode::MailboxWriteFailed
        | AtmErrorCode::MailboxLockFailed
        | AtmErrorCode::MailboxLockTimeout => {
            Some("Repair mailbox access or wait for the competing operation, then retry.")
        }
        _ => None,
    }
}

const fn request_guidance(code: AtmErrorCode) -> Option<&'static str> {
    match code {
        AtmErrorCode::MessageValidationFailed => {
            Some("Correct the invalid ATM request or state before retrying.")
        }
        _ => None,
    }
}
