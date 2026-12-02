//! Failure-only guard shared by runtime unit-test handshakes.

pub(crate) const HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(1800);
