#![cfg(test)]
//! Schedule-only optimistic adapter for deterministic scheduler tests.
use super::*;
use sc_storage::{Filter, Query, Reader, Transactional, Tx, Writer};
use std::{
    collections::BTreeMap,
    sync::{Condvar, Mutex},
};
type E = StorageError;
type V = StorageValue;
#[derive(Clone, Default)]
struct State {
    rows: BTreeMap<i64, Vec<V>>,
    next_id: i64,
    version: u64,
}
#[derive(Clone, Default)]
pub(super) struct MemoryStorage {
    state: Arc<Mutex<State>>,
    gate: Arc<Mutex<Option<CommitGate>>>,
    fail_select: Arc<AtomicBool>,
    fail_transaction: Arc<AtomicBool>,
}
pub(super) struct MemoryTx(State);
#[derive(Clone, Default)]
pub(super) struct CommitGate(Arc<(Mutex<(bool, bool)>, Condvar)>);
impl CommitGate {
    fn park(&self) {
        let (lock, changed) = &*self.0;
        let mut state = lock.lock().unwrap();
        state.0 = true;
        changed.notify_all();
        let (_state, timeout) = changed
            .wait_timeout_while(state, Duration::from_secs(1800), |s| !s.1)
            .unwrap();
        assert!(!timeout.timed_out(), "held commit was never released");
    }
    pub(super) fn wait_parked(&self) {
        let (lock, changed) = &*self.0;
        let (_state, timeout) = changed
            .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(1800), |s| !s.0)
            .unwrap();
        assert!(!timeout.timed_out(), "producer never reached commit");
    }
    pub(super) fn release(&self) {
        let (lock, changed) = &*self.0;
        lock.lock().unwrap().1 = true;
        changed.notify_all();
    }
}
impl MemoryStorage {
    pub(super) fn fail_next_select(&self) {
        self.fail_select.store(true, Ordering::SeqCst);
    }
    pub(super) fn fail_next_transaction(&self) {
        self.fail_transaction.store(true, Ordering::SeqCst);
    }
    pub(super) fn hold_commit(&self) -> CommitGate {
        let gate = CommitGate::default();
        *self.gate.lock().unwrap() = Some(gate.clone());
        gate
    }
    fn change<R>(&self, f: impl FnOnce(&mut State) -> Result<R, E>) -> Result<R, E> {
        let mut state = self.state.lock().unwrap();
        let result = f(&mut state)?;
        state.version += 1;
        Ok(result)
    }
}
fn table<T: StorageRow>() -> Result<(), E> {
    T::check()?;
    if T::TABLE != Schedule::TABLE {
        return Err(E::invalid("test adapter accepts only schedules"));
    }
    Ok(())
}
fn key(values: &[V]) -> Result<i64, E> {
    match values {
        [V::Integer(id)] => Ok(*id),
        _ => Err(E::invalid("schedule key must be one integer")),
    }
}
fn get<T: StorageRow>(state: &State, keys: &[V]) -> Result<Option<T>, E> {
    table::<T>()?;
    state
        .rows
        .get(&key(keys)?)
        .cloned()
        .map(T::decode)
        .transpose()
}
fn all(filter: &Filter) -> Result<(), E> {
    if filter.terms().next().is_some() {
        return Err(E::invalid("test adapter supports only all schedules"));
    }
    Ok(())
}
fn select<T: StorageRow>(state: &State, query: &Query) -> Result<Vec<T>, E> {
    table::<T>()?;
    all(query.filter())?;
    if !query.ordering().is_empty() || query.page() != (None, 0) {
        return Err(E::invalid("test adapter supports unpaged schedule reads"));
    }
    state.rows.values().cloned().map(T::decode).collect()
}
fn put<T: StorageRow>(state: &mut State, row: &T, insert: bool) -> Result<Vec<V>, E> {
    table::<T>()?;
    let mut values = row.values()?;
    if insert && T::GENERATED_KEY {
        state.next_id = state
            .next_id
            .checked_add(1)
            .ok_or_else(|| E::invalid("generated id exhausted"))?;
        values[0] = V::Integer(state.next_id);
    }
    let keys = T::key_values(&values)?;
    let id = key(&keys)?;
    if insert && state.rows.contains_key(&id) {
        return Err(E::new(
            StorageErrorKind::Constraint,
            "TEST.DUPLICATE",
            "duplicate schedule",
            false,
            "choose another id",
        ));
    }
    state.next_id = state.next_id.max(id);
    state.rows.insert(id, values);
    Ok(keys)
}
#[async_trait::async_trait]
impl Reader<Schedule> for MemoryStorage {
    async fn get(&self, keys: &[V]) -> Result<Option<Schedule>, E> {
        get(&self.state.lock().unwrap(), keys)
    }
    async fn select(&self, q: &Query) -> Result<Vec<Schedule>, E> {
        if self.fail_select.swap(false, Ordering::SeqCst) {
            return Err(E::invalid("controlled select failure"));
        }
        select(&self.state.lock().unwrap(), q)
    }
    async fn count(&self, f: &Filter) -> Result<u64, E> {
        all(f)?;
        Ok(self.state.lock().unwrap().rows.len() as u64)
    }
}
#[async_trait::async_trait]
impl Writer<Schedule> for MemoryStorage {
    async fn insert(&self, row: &Schedule) -> Result<Vec<V>, E> {
        self.change(|s| put(s, row, true))
    }
    async fn upsert(&self, row: &Schedule) -> Result<(), E> {
        self.change(|s| put(s, row, false).map(|_| ()))
    }
    async fn delete(&self, keys: &[V]) -> Result<bool, E> {
        self.change(|s| Ok(s.rows.remove(&key(keys)?).is_some()))
    }
    async fn delete_where(&self, f: &Filter) -> Result<u64, E> {
        all(f)?;
        self.change(|s| {
            let n = s.rows.len();
            s.rows.clear();
            Ok(n as u64)
        })
    }
}
#[async_trait::async_trait]
impl Tx for MemoryTx {
    async fn get<T: StorageRow>(&mut self, keys: &[V]) -> Result<Option<T>, E> {
        get(&self.0, keys)
    }
    async fn select<T: StorageRow>(&mut self, q: &Query) -> Result<Vec<T>, E> {
        select(&self.0, q)
    }
    async fn count<T: StorageRow>(&mut self, f: &Filter) -> Result<u64, E> {
        table::<T>()?;
        all(f)?;
        Ok(self.0.rows.len() as u64)
    }
    async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<V>, E> {
        put(&mut self.0, row, true)
    }
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        put(&mut self.0, row, false).map(|_| ())
    }
    async fn delete<T: StorageRow>(&mut self, keys: &[V]) -> Result<bool, E> {
        table::<T>()?;
        Ok(self.0.rows.remove(&key(keys)?).is_some())
    }
    async fn delete_where<T: StorageRow>(&mut self, f: &Filter) -> Result<u64, E> {
        table::<T>()?;
        all(f)?;
        let n = self.0.rows.len();
        self.0.rows.clear();
        Ok(n as u64)
    }
}
#[async_trait::async_trait]
impl Transactional for MemoryStorage {
    type Tx = MemoryTx;
    async fn transaction<R: Send, F>(&self, mut f: F) -> Result<R, E>
    where
        F: for<'t> FnMut(&'t mut MemoryTx) -> futures_util::future::BoxFuture<'t, Result<R, E>>
            + Send,
    {
        if self.fail_transaction.swap(false, Ordering::SeqCst) {
            return Err(E::invalid("controlled transaction failure"));
        }
        let mut attempts = 0;
        loop {
            let snapshot = self.state.lock().unwrap().clone();
            let version = snapshot.version;
            let mut tx = MemoryTx(snapshot);
            let result = f(&mut tx).await;
            let result = result.and_then(|value| {
                let gate = self.gate.lock().unwrap().take();
                if let Some(gate) = gate {
                    gate.park();
                }
                let mut current = self.state.lock().unwrap();
                if current.version != version {
                    return Err(E::new(
                        StorageErrorKind::Conflict,
                        "TEST.CONFLICT",
                        "snapshot changed",
                        true,
                        "retry",
                    ));
                }
                tx.0.version = version + 1;
                *current = tx.0;
                Ok(value)
            });
            match result {
                Err(mut error) => {
                    if error.retry(&mut attempts) {
                        continue;
                    }
                    return Err(error);
                }
                result => return result,
            }
        }
    }
}
