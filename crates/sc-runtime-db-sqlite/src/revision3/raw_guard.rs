//! SQLite authorizer gates transaction control only while a raw statement is prepared.
use rusqlite::{
    Connection,
    hooks::{AuthAction, AuthContext, Authorization},
};
use std::cell::Cell;
thread_local! { static RAW: Cell<bool> = const { Cell::new(false) }; }
pub(crate) fn install(connection: &mut Connection) -> rusqlite::Result<()> {
    connection.authorizer(Some(|context: AuthContext<'_>| {
        if RAW.get()
            && matches!(
                context.action,
                AuthAction::Transaction { .. } | AuthAction::Savepoint { .. }
            )
        {
            Authorization::Deny
        } else {
            Authorization::Allow
        }
    }))
}
pub(crate) struct Guard(bool);
impl Guard {
    pub(crate) fn enter() -> Self {
        Self(RAW.replace(true))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        RAW.set(self.0);
    }
}
