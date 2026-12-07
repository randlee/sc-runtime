//! One port implementation; mode modules supply only I/O and future syntax.
macro_rules! storage_ports {
    ($($async:ident)?; [$($wait:tt)*]; [$($attr:tt)*];
     $call:ident, $finish:ident, $submit:ident, $query:ident, $insert:ident, $execute:ident;
     $R:ident, $F:ident; [$($bound:tt)*]) => {
/// Exclusive owned native transaction handle. Transactional makes at most five attempts.
pub struct SqliteTx {
    driver: Driver,
    pending: bool,
}
$($attr)*
pub trait SqlReader {
    $($async)? fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E>;
}
$($attr)*
pub trait SqlWriter: SqlReader {
    $($async)? fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E>;
}
impl SqliteTx {
    $($async)? fn insert_encoded<T: StorageRow>(
        &mut self,
        sql: &str,
        values: &[V],
        key: Option<&[V]>,
    ) -> Result<Vec<V>, E> {
        if let Some(key) = key
            && self.get::<T>(key)$($wait)*?.is_some()
        {
            return Err(duplicate_key());
        }
        inserted::<T>(self.raw_query(sql, values, false)$($wait)*?)
    }


    $($async)? fn raw_query(&mut self, sql: &str, params: &[V], readonly: bool) -> Result<Vec<Vec<V>>, E> {
        let op = ReadOp::raw(sql.into(), {
            params.iter().try_for_each(V::validate)?;
            params.to_vec()
        }).read_only(readonly);
        self.pending = true;
        let result = self.driver.$call(|reply| Command::Read(op, reply))$($wait)*;
        self.pending = false;
        result
    }
    $($async)? fn write(&mut self, op: WriteOp) -> Result<u64, E> {
        self.pending = true;
        let result = self.driver.$call(|reply| Command::Write(op, reply))$($wait)*;
        self.pending = false;
        result
    }
    $($async)? fn raw_execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        params.iter().try_for_each(V::validate)?;
        let values = params.to_vec();
        self.write(WriteOp::UserRaw {
            sql: sql.into(),
            params: values,
        })
        $($wait)*
    }
}
$($attr)*
impl SqlReader for SqliteTx {
    $($async)? fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        self.raw_query(sql, params, true)$($wait)*
    }
}
$($attr)*
impl SqlWriter for SqliteTx {
    $($async)? fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        self.raw_execute(sql, params)$($wait)*
    }
}
$($attr)*
impl Tx for SqliteTx {
    $($async)? fn get<T: StorageRow>(&mut self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        let rows = self
            .raw_query(
                &format!(
                    "SELECT {} FROM {}{suffix}",
                    names(T::COLUMNS),
                    quote(T::TABLE)
                ),
                key,
                false,
            )
            $($wait)*?;
        rows.into_iter().next().map(T::decode).transpose()
    }
    $($async)? fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.raw_query(&sql, &values, false)
            $($wait)*?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    $($async)? fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(
            self.raw_query(
                &format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
                &values,
             false)
            $($wait)*?,
        )
    }
    $($async)? fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values, key) = insert_sql(row)?;
        self.insert_encoded::<T>(&sql, &values, key.as_deref())
            $($wait)*
    }
    $($async)? fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        let op = WriteOp::write(row)?;
        self.write(op)$($wait)*.map(|_| ())
    }
    $($async)? fn delete<T: StorageRow>(&mut self, key: &[V]) -> Result<bool, E> {
        self.write(WriteOp::delete::<T>(key)?)$($wait)*.map(|n| n != 0)
    }
    $($async)? fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.raw_execute(&format!("DELETE FROM {}{suffix}", quote(T::TABLE)), &values)
            $($wait)*
    }
}
$($attr)*
impl Transactional for SharedDb {
    type Tx = SqliteTx;
    $($async)? fn transaction<$R: Send, $F>(&self, mut f: $F) -> Result<$R, E>
    where
        $F: $($bound)*,
    {
        let mut attempts = 0;
        loop {
            let mut tx = SqliteTx::open(self)$($wait)*?;
            let mut result = f(&mut tx)$($wait)*;
            if result.is_ok() && (tx.pending || tx.driver.aborted()) {
                result = Err(E::invalid("operation was incomplete or SQLite aborted"));
            }
            let ending = tx.driver.$finish(result.is_ok())$($wait)*;
            let result = crate::transaction::finish_result(result, ending);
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
impl SharedDb {

    $($async)? fn $insert<T: StorageRow>(
        &self,
        sql: String,
        values: Vec<V>,
        key: Option<Vec<V>>,
    ) -> Result<Vec<V>, E> {
        Transactional::transaction(self, move |tx| {
            producer!((sql, values, key) { tx.insert_encoded::<T>(&sql, &values, key.as_deref())$($wait)* })
        })
        $($wait)*
    }
    $($async)? fn $execute(&self, sql: String, values: Vec<V>) -> Result<u64, E> {
        Transactional::transaction(self, move |tx| {
            producer!((sql, values) { tx.raw_execute(&sql, &values)$($wait)* })
        })
        $($wait)*
    }

}
$($attr)*
impl<T: StorageRow> Reader<T> for SharedDb {
    $($async)? fn get(&self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        self.$query(
            format!(
                "SELECT {} FROM {}{suffix}",
                names(T::COLUMNS),
                quote(T::TABLE)
            ),
            key.to_vec(),
        )
        $($wait)*?
        .into_iter()
        .next()
        .map(T::decode)
        .transpose()
    }
    $($async)? fn select(&self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.$query(sql, values)
            $($wait)*?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    $($async)? fn count(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(
            self.$query(
                format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
                values,
            )
            $($wait)*?,
        )
    }
}
$($attr)*
impl<T: StorageRow> Writer<T> for SharedDb {
    $($async)? fn insert(&self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values, key) = insert_sql(row)?;
        self.$insert::<T>(sql, values, key)$($wait)*
    }
    $($async)? fn upsert(&self, row: &T) -> Result<(), E> {
        self.writer.$submit(WriteOp::write(row)?)$($wait)*.map(|_| ())
    }
    $($async)? fn delete(&self, key: &[V]) -> Result<bool, E> {
        self.writer
            .$submit(WriteOp::delete::<T>(key)?)
            $($wait)*
            .map(|n| n != 0)
    }
    $($async)? fn delete_where(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.$execute(format!("DELETE FROM {}{suffix}", quote(T::TABLE)), values)
            $($wait)*
    }
}

    };
}
