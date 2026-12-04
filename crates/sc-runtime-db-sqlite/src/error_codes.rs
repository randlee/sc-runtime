//! Stable ATM-owned error-code registry.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AtmErrorCode {
    DaemonUnavailable,
    DaemonConnectionSaturated,
    MailboxReadFailed,
    MailboxWriteFailed,
    MailboxLockFailed,
    MailboxLockTimeout,
    MessageValidationFailed,
}

impl AtmErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DaemonUnavailable => "ATM_DAEMON_UNAVAILABLE",
            Self::DaemonConnectionSaturated => "ATM_DAEMON_CONNECTION_SATURATED",
            Self::MailboxReadFailed => "ATM_MAILBOX_READ_FAILED",
            Self::MailboxWriteFailed => "ATM_MAILBOX_WRITE_FAILED",
            Self::MailboxLockFailed => "ATM_MAILBOX_LOCK_FAILED",
            Self::MailboxLockTimeout => "ATM_MAILBOX_LOCK_TIMEOUT",
            Self::MessageValidationFailed => "ATM_MESSAGE_VALIDATION_FAILED",
        }
    }
}

impl fmt::Display for AtmErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
