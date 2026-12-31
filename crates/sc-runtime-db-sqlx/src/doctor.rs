//! Health probes use the application's existing pool and its acquisition policy.
use sqlx::{Connection, Database, Pool};

fn map_error(error: sqlx::Error) -> sc_error::Error {
    crate::common::driver(error, &[])
}

pub(crate) async fn health_check<DB: Database>(pool: &Pool<DB>) -> Result<(), sc_error::Error> {
    let mut connection = match pool.try_acquire() {
        Some(connection) => connection,
        None if pool.is_closed() => return Err(map_error(sqlx::Error::PoolClosed)),
        None if pool.size() < pool.options().get_max_connections() => {
            pool.acquire().await.map_err(map_error)?
        }
        None => return Err(map_error(sqlx::Error::PoolTimedOut)),
    };
    let result = connection.ping().await.map_err(map_error);
    connection.return_to_pool().await;
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn health_error_codes_distinguish_closed_and_exhausted_pool() {
        assert_eq!(
            super::map_error(sqlx::Error::PoolClosed).code(),
            sc_storage::codes::CLOSED
        );
        assert_eq!(
            super::map_error(sqlx::Error::PoolTimedOut).code(),
            sc_storage::codes::TIMEOUT
        );
    }
}
