//! Failure-only backstop; completion is driven by explicit test events.
pub(crate) const HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(1800);
