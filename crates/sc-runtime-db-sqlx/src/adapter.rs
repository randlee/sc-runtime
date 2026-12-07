//! Trait plumbing shared by the engine-specific SQL implementations.
macro_rules! adapter_traits {
    ($store:ident, $tx:ident) => {
        #[async_trait::async_trait]
        impl Tx for $tx {
            async fn get<T: StorageRow>(&mut self, k: &[V]) -> Result<Option<T>, E> {
                get::<T>(&mut self.tx, k).await
            }
            async fn select<T: StorageRow>(&mut self, q: &Query) -> Result<Vec<T>, E> {
                select(&mut self.tx, q).await
            }
            async fn count<T: StorageRow>(&mut self, f: &Filter) -> Result<u64, E> {
                count::<T>(&mut self.tx, f).await
            }
            async fn insert<T: StorageRow>(&mut self, r: &T) -> Result<Vec<V>, E> {
                insert(&mut self.tx, r).await
            }
            async fn upsert<T: StorageRow>(&mut self, r: &T) -> Result<(), E> {
                upsert(&mut self.tx, r).await
            }
            async fn delete<T: StorageRow>(&mut self, k: &[V]) -> Result<bool, E> {
                delete_key::<T>(&mut self.tx, k).await
            }
            async fn delete_where<T: StorageRow>(&mut self, f: &Filter) -> Result<u64, E> {
                delete::<T>(&mut self.tx, f).await
            }
        }
        #[async_trait::async_trait]
        impl Transactional for $store {
            type Tx = $tx;
            async fn transaction<R: Send, F>(&self, mut f: F) -> Result<R, E>
            where
                F: for<'t> FnMut(&'t mut Self::Tx) -> BoxFuture<'t, Result<R, E>> + Send,
            {
                let mut attempt = 0;
                loop {
                    attempt += 1;
                    let mut tx = $tx {
                        tx: begin(&self.pool).await?,
                    };
                    let mut result = f(&mut tx).await;
                    if result.is_ok() {
                        // Postgres turns COMMIT of an aborted transaction into ROLLBACK and reports Ok.
                        if let Err(error) = sqlx::query("SELECT 1").execute(&mut *tx.tx).await {
                            result = Err(driver(error));
                        }
                    }
                    let result = match result {
                        Ok(value) => tx.tx.commit().await.map(|_| value).map_err(driver),
                        Err(error) => {
                            // The producer's error is the result; a failed rollback drops the connection.
                            let _ = tx.tx.rollback().await;
                            Err(error)
                        }
                    };
                    match result {
                        // Conflicts carry retryable() true from driver(); the last one is returned as is.
                        Err(error) if error.kind() == K::Conflict && attempt < 5 => continue,
                        result => return result,
                    }
                }
            }
        }
        #[async_trait::async_trait]
        impl<T: StorageRow> Reader<T> for $store {
            async fn get(&self, key: &[V]) -> Result<Option<T>, E> {
                get::<T>(&mut *self.pool.acquire().await.map_err(driver)?, key).await
            }
            async fn select(&self, q: &Query) -> Result<Vec<T>, E> {
                select(&mut *self.pool.acquire().await.map_err(driver)?, q).await
            }
            async fn count(&self, f: &Filter) -> Result<u64, E> {
                count::<T>(&mut *self.pool.acquire().await.map_err(driver)?, f).await
            }
        }
        #[async_trait::async_trait]
        impl<T: StorageRow> Writer<T> for $store {
            async fn insert(&self, r: &T) -> Result<Vec<V>, E> {
                // A generated-key conversion error must roll the row back, so insert in a transaction.
                let mut tx = begin(&self.pool).await?;
                let key = insert(&mut tx, r).await?;
                tx.commit().await.map_err(driver)?;
                Ok(key)
            }
            async fn upsert(&self, r: &T) -> Result<(), E> {
                let encoded = values(r)?;
                self.transaction(move |tx| {
                    let encoded = encoded.clone();
                    Box::pin(async move { tx.upsert(&T::decode(encoded)?).await })
                })
                .await
            }
            async fn delete(&self, key: &[V]) -> Result<bool, E> {
                delete_key::<T>(&mut *self.pool.acquire().await.map_err(driver)?, key).await
            }
            async fn delete_where(&self, f: &Filter) -> Result<u64, E> {
                delete::<T>(&mut *self.pool.acquire().await.map_err(driver)?, f).await
            }
        }
    };
}

macro_rules! value_codec {
    ($database:ty, $row:ty) => {
        fn bind(b: &mut sqlx::QueryBuilder<$database>, v: &V) -> Result<(), E> {
            match v {
                V::Null => {
                    b.push("NULL");
                }
                V::Integer(n) => {
                    b.push_bind(*n);
                }
                V::Real(n) => {
                    b.push_bind(*n);
                }
                V::Text(s) => {
                    b.push_bind(s.clone());
                }
                V::Blob(s) => {
                    b.push_bind(s.clone());
                }
                _ => return Err(invalid("unsupported value")),
            };
            Ok(())
        }
        fn decode<T: StorageRow>(row: $row) -> Result<T, E> {
            let mut v = Vec::new();
            for i in 0..T::COLUMNS.len() {
                if row.try_get_raw(i).map_err(driver)?.is_null() {
                    v.push(V::Null)
                } else if let Ok(x) = row.try_get::<i64, _>(i) {
                    v.push(V::Integer(x))
                } else if let Ok(x) = row.try_get::<i32, _>(i) {
                    v.push(V::Integer(i64::from(x)))
                } else if let Ok(x) = row.try_get::<i16, _>(i) {
                    v.push(V::Integer(i64::from(x)))
                } else if let Ok(x) = row.try_get::<f64, _>(i) {
                    v.push(V::Real(x))
                } else if let Ok(x) = row.try_get::<f32, _>(i) {
                    v.push(V::Real(f64::from(x)))
                } else if let Ok(x) = row.try_get::<String, _>(i) {
                    v.push(V::Text(x))
                } else if let Ok(x) = row.try_get::<Vec<u8>, _>(i) {
                    v.push(V::Blob(x))
                } else {
                    return Err(invalid("unsupported database column type"));
                }
            }
            T::decode(v)
        }
    };
}

// Expanded separately for each engine; neither engine calls the other.
macro_rules! query_ops {
    ($database:ty, $connection:ty) => {
        fn page(b: &mut sqlx::QueryBuilder<$database>, q: &Query) -> Result<(), E> {
            let (limit, offset) = q.page();
            if limit.is_some() || offset > 0 {
                b.push(" LIMIT ")
                    .push_bind(
                        i64::try_from(limit.unwrap_or(i64::MAX as u64))
                            .map_err(|_| invalid("limit"))?,
                    )
                    .push(" OFFSET ")
                    .push_bind(i64::try_from(offset).map_err(|_| invalid("offset"))?);
            }
            Ok(())
        }
        fn filter<T: StorageRow>(
            b: &mut sqlx::QueryBuilder<$database>,
            f: &Filter,
            text_columns: &[String],
        ) -> Result<(), E> {
            row_type::<T>()?;
            f.validate::<T>()?;
            let mut first = true;
            for (col, op, vs) in f.terms() {
                b.push(if first { " WHERE " } else { " AND " });
                first = false;
                if op == "in" && vs.is_empty() {
                    b.push("1=0");
                    continue;
                }
                b.push(ordered_column(col, text_columns));
                match op {
                    "is_null" => {
                        b.push(" IS NULL");
                    }
                    "is_not_null" => {
                        b.push(" IS NOT NULL");
                    }
                    "in" => {
                        b.push(" IN (");
                        for (i, v) in vs.iter().enumerate() {
                            if i > 0 {
                                b.push(",");
                            }
                            bind(b, v)?;
                        }
                        b.push(")");
                    }
                    _ => {
                        let sym = match op {
                            "eq" => " = ",
                            "ne" => " <> ",
                            "lt" => " < ",
                            "le" => " <= ",
                            "gt" => " > ",
                            "ge" => " >= ",
                            "like" => " LIKE ",
                            _ => return Err(invalid("unknown filter")),
                        };
                        b.push(sym);
                        bind(
                            b,
                            vs.first().ok_or_else(|| invalid("missing filter value"))?,
                        )?;
                    }
                }
            }
            Ok(())
        }
        async fn get<T: StorageRow>(c: &mut $connection, key: &[V]) -> Result<Option<T>, E> {
            Ok(select::<T>(c, &Query::new(key_filter::<T>(key)?).limit(1))
                .await?
                .pop())
        }
        async fn delete_key<T: StorageRow>(c: &mut $connection, key: &[V]) -> Result<bool, E> {
            Ok(delete::<T>(c, &key_filter::<T>(key)?).await? > 0)
        }
        async fn select<T: StorageRow>(c: &mut $connection, q: &Query) -> Result<Vec<T>, E> {
            q.validate::<T>()?;
            let text_columns = text_columns::<T>(c).await?;
            let mut b = sqlx::QueryBuilder::<$database>::new(format!(
                "SELECT {} FROM {}",
                names(T::COLUMNS),
                quote(T::TABLE)
            ));
            filter::<T>(&mut b, q.filter(), &text_columns)?;
            for (i, (col, dir)) in q.ordering().iter().enumerate() {
                b.push(if i == 0 { " ORDER BY " } else { "," })
                    .push(ordered_column(col, &text_columns))
                    .push(match dir {
                        Dir::Asc => " ASC",
                        Dir::Desc => " DESC",
                    });
            }
            page(&mut b, q)?;
            let rows = b.build().fetch_all(c).await.map_err(driver)?;
            rows.into_iter().map(decode::<T>).collect()
        }
        async fn count<T: StorageRow>(c: &mut $connection, f: &Filter) -> Result<u64, E> {
            let text_columns = text_columns::<T>(c).await?;
            let mut b = sqlx::QueryBuilder::<$database>::new(format!(
                "SELECT COUNT(*) FROM {}",
                quote(T::TABLE)
            ));
            filter::<T>(&mut b, f, &text_columns)?;
            let r = b.build().fetch_one(c).await.map_err(driver)?;
            let n: i64 = r.try_get(0).map_err(driver)?;
            u64::try_from(n).map_err(|_| invalid("negative count"))
        }
        async fn delete<T: StorageRow>(c: &mut $connection, f: &Filter) -> Result<u64, E> {
            let text_columns = text_columns::<T>(c).await?;
            let mut b =
                sqlx::QueryBuilder::<$database>::new(format!("DELETE FROM {}", quote(T::TABLE)));
            filter::<T>(&mut b, f, &text_columns)?;
            Ok(b.build().execute(c).await.map_err(driver)?.rows_affected())
        }
    };
}

// Shared insertion flow; engine hooks own their SQL and generated-key handling.
macro_rules! insert_ops {
    ($database:ty, $connection:ty) => {
        async fn insert_with_mode<T: StorageRow>(
            c: &mut $connection,
            row: &T,
            upsert: bool,
        ) -> Result<Vec<V>, E> {
            let vals = values(row)?;
            let key = crate::common::key_values::<T>(&vals);
            let pairs = T::COLUMNS
                .iter()
                .zip(vals.iter())
                .filter(|(col, _)| upsert || !T::GENERATED_KEY || !T::KEY_COLUMNS.contains(col))
                .collect::<Vec<_>>();
            let mut b =
                sqlx::QueryBuilder::<$database>::new(format!("INSERT INTO {}", quote(T::TABLE)));
            if pairs.is_empty() {
                b.push(EMPTY_INSERT);
            } else {
                b.push(format!(
                    " ({}) VALUES (",
                    pairs
                        .iter()
                        .map(|(col, _)| quote(col))
                        .collect::<Vec<_>>()
                        .join(",")
                ));
                for (i, (_, value)) in pairs.iter().enumerate() {
                    if i > 0 {
                        b.push(",");
                    }
                    bind(&mut b, value)?;
                }
                b.push(")");
            }
            insert_tail::<T>(&mut b, upsert);
            finish_insert(&mut b, c, T::GENERATED_KEY && !upsert, key).await
        }
        async fn insert<T: StorageRow>(c: &mut $connection, row: &T) -> Result<Vec<V>, E> {
            insert_with_mode(c, row, false).await
        }
    };
}

macro_rules! engine_store {
    ($store:ident, $tx:ident, $pool:ty, $database:ty, $delimiter:literal) => {
        /// Storage adapter sharing an existing SQLx connection pool.
        #[derive(Clone, Debug)]
        pub struct $store {
            pool: $pool,
        }
        impl $store {
            /// Uses the supplied pool without creating a separate pool.
            pub fn new(pool: $pool) -> Self {
                Self { pool }
            }
        }
        /// Exclusive transaction handle. Conflicts are retried at most five times.
        pub struct $tx {
            tx: sqlx::Transaction<'static, $database>,
        }
        fn driver(error: sqlx::Error) -> E {
            crate::common::driver(error, CONFLICTS)
        }
        fn quote(s: &str) -> String {
            format!(
                "{0}{1}{0}",
                $delimiter,
                s.replace($delimiter, &format!("{0}{0}", $delimiter))
            )
        }
        fn names(s: &[&str]) -> String {
            s.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",")
        }
        adapter_traits!($store, $tx);
    };
}
