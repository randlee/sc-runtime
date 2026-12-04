//! Test-only observations emitted after storage calls complete.
use crate::{RunOutcome, ScheduleId};

/// The operation completed by the test-owned storage observer.
#[derive(Clone, Debug, PartialEq)]
pub enum TestStorageOperation {
    /// Reloaded active schedules.
    List,
    /// Recorded a run outcome.
    Run(RunOutcome),
    /// Updated a next occurrence.
    Next,
    /// Ended a schedule with a reason.
    Stop(String),
    /// Disabled a schedule with a reason.
    Disable(String),
}
/// Whether the operation changed a row, or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStorageOutcome {
    /// The call completed, carrying whether it changed a row.
    Applied(bool),
    /// The call returned an error.
    Failed,
}
/// One completed storage call for causal test coordination.
#[derive(Clone, Debug, PartialEq)]
pub struct TestStorageEvent {
    /// Completed operation.
    pub operation: TestStorageOperation,
    /// Schedule identity, absent for a list.
    pub id: Option<ScheduleId>,
    /// Completed operation result.
    pub outcome: TestStorageOutcome,
}
