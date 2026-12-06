//! Internal async dispatch for the bundled storage adapters.
#[cfg(feature = "blocking")]
use crate::ScheduleStore;
use crate::{
    CronError, CronStorage, Generation, NewSchedule, RunOutcome, ScheduleId, ScheduleName,
    ScheduleQuery, StoreOperationContext, Timestamp,
};
use std::{any::Any, future::Future, pin::Pin, sync::Arc};

/// A successful reply containing the concrete result for its request.
///
/// `Create` returns `Schedule`, `Get` returns `Option<Schedule>`, `List`
/// returns `Vec<Schedule>`, `Query` returns `SchedulePage`, and `Replace`
/// returns `Option<Schedule>`. All other requests return `bool`.
pub(crate) type Value = Box<dyn Any + Send>;
/// Asynchronous result of a store request.
pub(crate) type Reply = Pin<Box<dyn Future<Output = Result<Value, CronError>> + Send>>;
/// Operations accepted by an [`AsyncStore`]. Successful reply types are
/// listed on [`Value`]; implementors must box the matching concrete type.
pub enum Request {
    Create(NewSchedule, Timestamp),
    Get(ScheduleId),
    List,
    Query(ScheduleQuery),
    Record(ScheduleId, Generation, Timestamp, Timestamp, RunOutcome),
    Next(ScheduleId, Generation, Timestamp),
    RestoreNext(ScheduleId, Generation, Timestamp, Timestamp),
    Stop(ScheduleId, Generation, Timestamp, String),
    Disable(ScheduleId, Generation, Timestamp, Option<Timestamp>, String),
    Flags(Vec<(ScheduleName, bool)>),
    Replace(NewSchedule, bool, Timestamp, Vec<(ScheduleName, bool)>),
}
pub(crate) mod sealed {
    use super::{Reply, Request, StoreOperationContext};
    use std::sync::Arc;

    pub trait Sealed {
        fn execute(
            self: Arc<Self>,
            request: Request,
            context: Option<StoreOperationContext>,
        ) -> Reply;
    }
}

impl sealed::Sealed for CronStorage {
    fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply {
        Box::pin(async move {
            use crate::storage::Change;
            match request {
                Request::Create(row, at) => boxed(self.create_scoped(&row, at, context).await),
                Request::Get(id) => boxed(self.get_scoped(id, context.as_ref()).await),
                Request::List => boxed(self.list_active_scoped(context.as_ref()).await),
                Request::Query(query) => boxed(self.query_scoped(&query, context.as_ref()).await),
                Request::Record(id, generation, at, occurrence, outcome) => boxed(
                    self.change(
                        id,
                        generation,
                        Change::Record(at, occurrence, outcome),
                        context,
                    )
                    .await,
                ),
                Request::Next(id, generation, at) => {
                    boxed(self.change(id, generation, Change::Next(at), context).await)
                }
                Request::RestoreNext(id, generation, expected, previous) => boxed(
                    self.change(
                        id,
                        generation,
                        Change::RestoreNext(expected, previous),
                        context,
                    )
                    .await,
                ),
                Request::Stop(id, generation, at, reason) => boxed(
                    self.change(id, generation, Change::Stop(at, reason), context)
                        .await,
                ),
                Request::Disable(id, generation, at, occurrence, reason) => boxed(
                    self.change(
                        id,
                        generation,
                        Change::Disable(at, occurrence, reason),
                        context,
                    )
                    .await,
                ),
                Request::Flags(flags) => boxed(self.set_enabled_many_scoped(&flags, context).await),
                Request::Replace(row, enabled, at, flags) => boxed(
                    self.replace_scoped(&row, enabled, at, &flags, context)
                        .await,
                ),
            }
        })
    }
}
#[cfg(feature = "blocking")]
impl sealed::Sealed for crate::BlockingCronStorage {
    fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply {
        Box::pin(async move {
            let physical = crate::operation::PHYSICAL.try_with(Arc::clone).ok();
            tokio::task::spawn_blocking(move || {
                let _physical = physical;
                match context {
                    Some(context) => {
                        self.with_operation_context(&context, |store| sync_execute(store, request))
                    }
                    None => sync_execute(self.as_ref(), request),
                }
            })
            .await
            .map_err(|error| {
                crate::StoreError::new(crate::StoreErrorKind::Other, "store_task_failed")
                    .with_source(error)
            })?
        })
    }
}

/// Async schedule-store port used by the scheduler.
///
/// The implementations are the bundled storage adapters. Applications supply
/// storage through `sc-storage` rather than implementing this scheduler port.
///
/// ```compile_fail
/// struct External;
/// // The seal is private, so downstream crates cannot implement this port.
/// impl sc_cron::async_store::sealed::Sealed for External {}
/// ```
pub trait AsyncStore: sealed::Sealed + Send + Sync {
    fn limits(&self) -> crate::ScheduleLimits;
    fn attach_logger(&self, _logger: sc_command::observability::SharedCanonicalLog) {}
}
fn boxed<T: Send + 'static>(result: Result<T, CronError>) -> Result<Value, CronError> {
    result.map(|x| Box::new(x) as Value)
}
#[cfg(feature = "blocking")]
fn sync_execute(store: &crate::BlockingCronStorage, request: Request) -> Result<Value, CronError> {
    match request {
        Request::Create(row, at) => boxed(store.create(&row, at)),
        Request::Get(id) => boxed(store.get(id)),
        Request::List => boxed(store.list_active()),
        Request::Query(query) => boxed(store.query(&query)),
        Request::Record(id, generation, at, occurrence, outcome) => {
            boxed(store.record_run(id, generation, at, occurrence, &outcome))
        }
        Request::Next(id, generation, at) => boxed(store.set_next(id, generation, at)),
        Request::RestoreNext(id, generation, expected, previous) => boxed(store.change(
            id,
            generation,
            crate::storage::Change::RestoreNext(expected, previous),
        )),
        Request::Stop(id, generation, at, reason) => boxed(store.stop(id, generation, at, &reason)),
        Request::Disable(id, generation, at, occurrence, reason) => boxed(store.change(
            id,
            generation,
            crate::storage::Change::Disable(at, occurrence, reason),
        )),
        Request::Flags(flags) => boxed(store.set_enabled_many(&flags)),
        Request::Replace(row, enabled, at, flags) => {
            boxed(store.replace_and_set_enabled(&row, enabled, at, &flags))
        }
    }
}
#[cfg(feature = "blocking")]
impl AsyncStore for crate::BlockingCronStorage {
    fn limits(&self) -> crate::ScheduleLimits {
        ScheduleStore::limits(self)
    }
}
impl AsyncStore for CronStorage {
    fn limits(&self) -> crate::ScheduleLimits {
        CronStorage::limits(self)
    }
    fn attach_logger(&self, logger: sc_command::observability::SharedCanonicalLog) {
        CronStorage::attach_logger(self, logger);
    }
}
pub(crate) async fn execute<T: Send + 'static>(
    store: Arc<dyn AsyncStore>,
    request: Request,
    context: Option<StoreOperationContext>,
) -> Result<T, CronError> {
    store
        .execute(request, context)
        .await?
        .downcast::<T>()
        .map(|value| *value)
        .map_err(|_| {
            crate::StoreError::new(crate::StoreErrorKind::Other, "store_result_type_mismatch")
                .into()
        })
}

pub(crate) async fn get_scoped(
    store: &Arc<dyn AsyncStore>,
    id: ScheduleId,
    context: Option<&StoreOperationContext>,
) -> Result<Option<crate::Schedule>, CronError> {
    execute(Arc::clone(store), Request::Get(id), context.cloned()).await
}
pub(crate) async fn list_active_scoped(
    store: &Arc<dyn AsyncStore>,
    context: Option<&StoreOperationContext>,
) -> Result<Vec<crate::Schedule>, CronError> {
    execute(Arc::clone(store), Request::List, context.cloned()).await
}
pub(crate) async fn query_scoped(
    store: &Arc<dyn AsyncStore>,
    query: &ScheduleQuery,
    context: Option<&StoreOperationContext>,
) -> Result<crate::SchedulePage, CronError> {
    execute(
        Arc::clone(store),
        Request::Query(query.clone()),
        context.cloned(),
    )
    .await
}
pub(crate) async fn change(
    store: &Arc<dyn AsyncStore>,
    id: ScheduleId,
    generation: Generation,
    change: crate::storage::Change,
    context: Option<StoreOperationContext>,
) -> Result<bool, CronError> {
    let request = match change {
        crate::storage::Change::Record(at, occurrence, outcome) => {
            Request::Record(id, generation, at, occurrence, outcome)
        }
        crate::storage::Change::Next(at) => Request::Next(id, generation, at),
        crate::storage::Change::RestoreNext(expected, previous) => {
            Request::RestoreNext(id, generation, expected, previous)
        }
        crate::storage::Change::Stop(at, reason) => Request::Stop(id, generation, at, reason),
        crate::storage::Change::Disable(at, occurrence, reason) => {
            Request::Disable(id, generation, at, occurrence, reason)
        }
    };
    execute(Arc::clone(store), request, context).await
}

/// Runs a store operation under a controller-owned physical scope when supported.
pub(crate) async fn scoped_call<T, F, Fut>(
    store: Arc<dyn AsyncStore>,
    controller: Arc<crate::operation::Controller>,
    cooperative: bool,
    cleanup: bool,
    operation: F,
) -> Result<T, CronError>
where
    T: Send + 'static,
    F: FnOnce(Arc<dyn AsyncStore>, Option<StoreOperationContext>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, CronError>> + Send + 'static,
{
    if !cooperative {
        return operation(store, None).await;
    }
    let root = StoreOperationContext::root(Arc::clone(&controller));
    let context = if cleanup { root.terminal() } else { root };
    if let Err(error) = context.check() {
        if context.cleanup {
            controller.record_cleanup(crate::TransactionOutcome {
                admission: crate::CommitAdmission::NotAttempted,
                persistence: crate::PersistenceOutcome::NoMutationAttempted,
                completed_after_cutoff: true,
            });
        }
        return Err(error);
    }
    let guard = controller.register(context.cleanup, context.external_deadline(), false)?;
    controller
        .run(guard, async move { operation(store, Some(context)).await })
        .await
}

pub(crate) fn persistence_requires_reconciliation(cooperative: bool, error: &CronError) -> bool {
    cooperative
        && matches!(error, CronError::Store(error) if error.kind() == crate::StoreErrorKind::Indeterminate || error.transaction_outcome().is_some_and(|outcome| matches!(outcome.persistence, crate::PersistenceOutcome::Committed | crate::PersistenceOutcome::Indeterminate)))
}
