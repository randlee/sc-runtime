#![cfg(any(feature = "async", feature = "sync"))]
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{
    StorageRow, StorageValue as V, compat::StorageError as E, compat::StorageErrorKind as K,
};
use std::sync::Arc;
#[derive(Debug, Clone, PartialEq)]
struct Item {
    id: i64,
    name: String,
    score: Option<i64>,
}
impl StorageRow for Item {
    const TABLE: &'static str = "items";
    const COLUMNS: &'static [&'static str] = &["id", "name", "score"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Integer(self.id),
            V::Text(self.name.clone()),
            self.score.map(V::Integer).unwrap_or(V::Null),
        ])
    }
    fn decode(values: Vec<V>) -> Result<Self, E> {
        match values.as_slice() {
            [V::Integer(id), V::Text(name), V::Integer(score)] => Ok(Self {
                id: *id,
                name: name.clone(),
                score: Some(*score),
            }),
            [V::Integer(id), V::Text(name), V::Null] => Ok(Self {
                id: *id,
                name: name.clone(),
                score: None,
            }),
            _ => Err(failure(K::SchemaMismatch, "invalid item")),
        }
    }
}
#[derive(Debug, PartialEq)]
struct Pair {
    a: String,
    b: i64,
    body: String,
}
impl StorageRow for Pair {
    const TABLE: &'static str = "pairs";
    const COLUMNS: &'static [&'static str] = &["a", "b", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["b", "a"];
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Text(self.a.clone()),
            V::Integer(self.b),
            V::Text(self.body.clone()),
        ])
    }
    fn decode(v: Vec<V>) -> Result<Self, E> {
        match v.as_slice() {
            [V::Text(a), V::Integer(b), V::Text(body)] => Ok(Self {
                a: a.clone(),
                b: *b,
                body: body.clone(),
            }),
            _ => Err(failure(K::SchemaMismatch, "invalid pair")),
        }
    }
}
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::compat::StorageError> {
        Ok(())
    }
}
fn database() -> (tempfile::TempDir, SharedDb) {
    let directory = tempfile::tempdir().unwrap();
    let db = SharedDb::new(
        directory.path().join("native.sqlite"),
        Arc::new(Observer),
        SharedReadPoolConfig::default(),
    )
    .unwrap();
    db.apply_schema("PRAGMA foreign_keys=ON; CREATE TABLE items(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL,score INTEGER); CREATE TABLE pairs(a TEXT,b INTEGER,body TEXT,PRIMARY KEY(a,b)); CREATE TABLE aux(item_id INTEGER,detail TEXT); CREATE TABLE fk(parent INTEGER REFERENCES items(id) DEFERRABLE INITIALLY DEFERRED);").unwrap();
    (directory, db)
}
fn item(name: &str, score: Option<i64>) -> Item {
    Item {
        id: 0,
        name: name.into(),
        score,
    }
}
fn failure(kind: K, message: &str) -> E {
    sc_storage::compat::new(kind, "TEST", message, kind == K::Conflict, "inspect test")
}
#[cfg(feature = "async")]
#[path = "ports/async.rs"]
mod async_contract;
#[cfg(feature = "sync")]
#[path = "ports/sync.rs"]
mod sync_contract;
struct BadGenerated;
impl StorageRow for BadGenerated {
    const TABLE: &'static str = "text_keys";
    const COLUMNS: &'static [&'static str] = &["id", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![V::Null, V::Text("must not persist".into())])
    }
    fn decode(_: Vec<V>) -> Result<Self, E> {
        Err(failure(
            K::SchemaMismatch,
            "test refuses text generated key",
        ))
    }
}
