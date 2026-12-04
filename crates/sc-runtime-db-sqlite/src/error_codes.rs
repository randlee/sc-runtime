//! Stable ATM-owned error-code registry.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAtmErrorCode(pub String);

impl fmt::Display for UnknownAtmErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown ATM error code: {}", self.0)
    }
}

impl std::error::Error for UnknownAtmErrorCode {}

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

impl FromStr for AtmErrorCode {
    type Err = UnknownAtmErrorCode;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_known_error_code(value).ok_or_else(|| UnknownAtmErrorCode(value.to_owned()))
    }
}

fn parse_known_error_code(value: &str) -> Option<AtmErrorCode> {
    parse_daemon_or_address_code(value)
        .or_else(|| parse_mailbox_or_validation_code(value))
}

fn parse_daemon_or_address_code(value: &str) -> Option<AtmErrorCode> {
    Some(match value {
        "ATM_DAEMON_UNAVAILABLE" => AtmErrorCode::DaemonUnavailable,
        "ATM_DAEMON_CONNECTION_SATURATED" => AtmErrorCode::DaemonConnectionSaturated,
        _ => return None,
    })
}

fn parse_mailbox_or_validation_code(value: &str) -> Option<AtmErrorCode> {
    Some(match value {
        "ATM_MAILBOX_READ_FAILED" => AtmErrorCode::MailboxReadFailed,
        "ATM_MAILBOX_WRITE_FAILED" => AtmErrorCode::MailboxWriteFailed,
        "ATM_MAILBOX_LOCK_FAILED" => AtmErrorCode::MailboxLockFailed,
        "ATM_MAILBOX_LOCK_TIMEOUT" => AtmErrorCode::MailboxLockTimeout,
        "ATM_MESSAGE_VALIDATION_FAILED" => AtmErrorCode::MessageValidationFailed,
        _ => return None,
    })
}

impl fmt::Display for AtmErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for AtmErrorCode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AtmErrorCode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}
