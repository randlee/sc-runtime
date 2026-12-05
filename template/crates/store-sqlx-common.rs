use futures_util::TryStreamExt;
use schema::{
    EngineStore, RowRecord, TableName, check_read_limit, check_write_limit,
};

impl EngineStore for Store {
    fn open(
        cfg: &schema::OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::connect(cfg)
    }

    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, StoreError> {
        table.require_widgets()?;
        self.read_widget_rows().await
    }

    async fn write_rows(&self, table: &TableName, rows: &[RowRecord]) -> Result<(), StoreError> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        self.write_widget_rows(rows).await
    }
}

fn map_driver_error(
    fallback: StoreCode,
    err: sqlx::Error,
    transient: bool,
    engine: &str,
    message: String,
) -> StoreError {
    if matches!(err, sqlx::Error::PoolTimedOut) {
        return StoreError::new(
            StoreCode::Unavailable,
            format!("{engine} pool acquire timed out"),
        );
    }
    if transient {
        return StoreError::new(StoreCode::Unavailable, message);
    }
    if err.as_database_error().is_some_and(|db| {
        db.is_unique_violation() || db.is_foreign_key_violation() || db.is_check_violation()
    }) {
        return StoreError::new(StoreCode::Conflict, message);
    }
    StoreError::new(fallback, message)
}

impl Store {
    async fn read_widget_rows(&self) -> Result<Vec<RowRecord>, StoreError> {
        let mut fetched = sqlx::query_as::<_, (String, String)>(READ_WIDGETS_SQL)
            .fetch(self.read_pool());
        let mut rows = Vec::new();
        while let Some(row) = fetched
            .try_next()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?
        {
            check_read_limit(&TableName::widgets(), rows.len() + 1)?;
            rows.push(schema::widget_record_from_columns(row.0, row.1)?);
        }
        Ok(rows)
    }

    async fn write_widget_rows(&self, rows: &[RowRecord]) -> Result<(), StoreError> {
        let mut tx = self
            .write_pool()
            .begin()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Connection, err))?;
        for row in rows {
            if row.table != schema::WIDGETS_TABLE {
                return Err(StoreError::new(
                    StoreCode::Query,
                    "row table does not match the destination table",
                ));
            }
            let widget = schema::widget_from_payload(&row.payload)?;
            let id = widget.id.as_str();
            let name = widget.name.as_str();
            Self::check_column_limits(id, name)?;
            sqlx::query(WRITE_WIDGET_SQL)
                .bind(id)
                .bind(name)
                .execute(&mut *tx)
                .await
                .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        }
        tx.commit()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(())
    }

    async fn probe(&self) -> Result<(), StoreError> {
        sqlx::query(PROBE_SQL)
            .fetch_optional(self.read_pool())
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(())
    }
}
