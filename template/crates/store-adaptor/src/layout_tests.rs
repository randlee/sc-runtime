#[cfg(test)]
mod layout_tests {
    use schema::{RowRecord, TableName};

    use crate::Rollup;

    #[test]
    fn membership_matches_the_layout_engine() {
        let flags = crate::layout_flags().expect("membership");
        assert!(flags.sqlite_only.is_empty());
        assert!(flags.remote_only.is_empty());
        assert!(flags.column_on_one_side.is_empty());
        flags
            .ensure_shared_table("widgets")
            .expect("widgets are shared");
        assert!(
            crate::REMOTE_ENGINE == "postgres" || crate::REMOTE_ENGINE == "mysql",
            "{}",
            crate::REMOTE_ENGINE
        );
        let rows = [RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"w1"}"#.to_vec(),
        }];
        assert_eq!(
            crate::CopyRollup.rollup(&rows, &flags.column_on_one_side),
            rows
        );
    }
}
