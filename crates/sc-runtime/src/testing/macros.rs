//! Declarative macros over the runtime test support.

/// Generates the generic REST contract tests for one app.
///
/// `harness` names an `async fn() -> RouterHarness` (fresh stores per test).
/// Each case is `{ path, body, expect }`: `body` is a closure from the last
/// successful case's `data` to the request JSON, and `expect` is `ok` or
/// `err("CODE", Kind)`. `present_paths` lists non-op routes (such as `/ready`)
/// that `/openapi.json` must list. A case or an absent path (`{ path: P }`) may carry `#[cfg(..)]`.
///
/// Generated tests (module `$name`): `envelope_contract`, `health_is_liveness`,
/// `openapi_lists_ops_and_omits_absent`, `malformed_bodies_are_client_errors`,
/// `unknown_path_is_not_found`.
#[macro_export]
macro_rules! contract_suite {
    (
        name: $name:ident,
        harness: $harness:path,
        cases: [ $( $(#[$cm:meta])* { path: $path:expr, body: $body:expr, expect: $($expect:tt)+ } ),+ $(,)? ]
        $(, present_paths: [ $( $(#[$pm:meta])* { path: $present:expr } ),* $(,)? ] )?
        $(, absent_paths: [ $( $(#[$am:meta])* { path: $absent:expr } ),* $(,)? ] )?
        $(,)?
    ) => {
        mod $name {
            #[allow(unused_imports)]
            use super::*;

            fn cases() -> ::std::vec::Vec<$crate::testing::Case> {
                #[allow(unused_mut)]
                let mut cases = ::std::vec::Vec::new();
                $(
                    $(#[$cm])*
                    cases.push($crate::testing::Case::new(
                        $path,
                        $body,
                        $crate::__contract_expect!($($expect)+),
                    ));
                )+
                cases
            }

            fn op_paths() -> ::std::vec::Vec<&'static str> {
                let mut paths: ::std::vec::Vec<&'static str> = cases().iter().map(|case| case.path).collect();
                $( $(
                    $(#[$pm])*
                    paths.push($present);
                )* )?
                paths.sort_unstable();
                paths.dedup();
                paths
            }

            fn operation_paths() -> ::std::vec::Vec<&'static str> {
                let mut paths: ::std::vec::Vec<&'static str> = cases().iter().map(|case| case.path).collect();
                paths.sort_unstable();
                paths.dedup();
                paths
            }

            #[allow(unused_mut, clippy::vec_init_then_push)]
            fn absent() -> ::std::vec::Vec<&'static str> {
                let mut absent = ::std::vec::Vec::new();
                $( $(
                    $(#[$am])*
                    absent.push($absent);
                )* )?
                absent
            }

            #[test]
            fn envelope_contract() {
                $crate::testing::block_on(async {
                    let harness = $harness().await;
                    $crate::testing::run_cases(&harness, &cases()).await;
                });
            }

            #[test]
            fn health_is_liveness() {
                $crate::testing::block_on(async {
                    $crate::testing::check_health(&$harness().await).await;
                });
            }

            #[test]
            fn openapi_lists_ops_and_omits_absent() {
                $crate::testing::block_on(async {
                    let harness = $harness().await;
                    $crate::testing::check_openapi(&harness, &op_paths(), &absent()).await;
                });
            }

            #[test]
            fn malformed_bodies_are_client_errors() {
                $crate::testing::block_on(async {
                    let harness = $harness().await;
                    $crate::testing::check_malformed_bodies(&harness, &operation_paths()).await;
                });
            }

            #[test]
            fn unknown_path_is_not_found() {
                $crate::testing::block_on(async {
                    $crate::testing::check_unknown_path(&$harness().await).await;
                });
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __contract_expect {
    (ok) => {
        $crate::testing::Expect::Ok
    };
    (err($code:expr, $kind:ident)) => {
        $crate::testing::Expect::Err {
            code: $code,
            kind: $crate::testing::ErrorKind::$kind,
        }
    };
}

/// Runs the engine-store contract against one store type.
///
/// `schema` names the app's schema crate (it must provide `EngineStore`,
/// `OpenConfig`, `RowRecord`, `StoreCode`, `TableName`, `MAX_PAIRING_ROWS`
/// and `MAX_ROW_PAYLOAD_BYTES`). `config` is a closure from a fresh temporary
/// directory path to the store's `OpenConfig`.
#[macro_export]
macro_rules! store_conformance {
    (name: $name:ident, schema: $schema:ident, store: $store:ty, config: $config:expr $(,)?) => {
        mod $name {
            use $schema::{EngineStore, OpenConfig, RowRecord, StoreCode, TableName};

            const VALID_ROW: &[u8] = br#"{"id":"abc","name":"bolt"}"#;

            fn sorted_rows(mut rows: ::std::vec::Vec<RowRecord>) -> ::std::vec::Vec<RowRecord> {
                rows.sort_by(|left, right| left.payload.cmp(&right.payload));
                rows
            }

            fn row(payload: &[u8]) -> RowRecord {
                RowRecord {
                    table: TableName::widgets(),
                    payload: payload.to_vec(),
                }
            }

            #[test]
            fn engine_store_contract() {
                $crate::testing::block_on(async {
                    let dir = $crate::testing::temp_dir();
                    let make_config: fn(&::std::path::Path) -> OpenConfig = $config;
                    let config = make_config(dir.path());
                    run::<$store>(&config).await;
                });
            }

            async fn run<S: EngineStore>(config: &OpenConfig) {
                let store = S::open(config).await.expect("open contract store");

                let written = row(VALID_ROW);
                store
                    .write_rows(&TableName::widgets(), std::slice::from_ref(&written))
                    .await
                    .expect("write");
                let rows = store.read_rows(&TableName::widgets()).await.expect("read");
                assert_eq!(rows, vec![written]);

                let replaced = row(br#"{"id":"abc","name":"nut"}"#);
                store
                    .write_rows(&TableName::widgets(), std::slice::from_ref(&replaced))
                    .await
                    .expect("replace");
                assert_eq!(
                    store
                        .read_rows(&TableName::widgets())
                        .await
                        .expect("read replacement"),
                    vec![replaced.clone()]
                );

                let case_distinct = row(br#"{"id":"ABC","name":"nut"}"#);
                store
                    .write_rows(&TableName::widgets(), std::slice::from_ref(&case_distinct))
                    .await
                    .expect("case-distinct id");
                let both = sorted_rows(vec![replaced.clone(), case_distinct.clone()]);
                assert_eq!(
                    sorted_rows(
                        store
                            .read_rows(&TableName::widgets())
                            .await
                            .expect("read case-distinct id")
                    ),
                    both
                );

                let error = store
                    .write_rows(&TableName::widgets(), &[row(VALID_ROW), row(b"not-json")])
                    .await
                    .expect_err("bad payload");
                assert_eq!(error.code, StoreCode::Query);
                assert!(error.to_string().starts_with("Query:"));
                assert!(std::error::Error::source(&error).is_none());
                assert!(!error.code.is_retryable());
                assert_eq!(
                    sorted_rows(
                        store
                            .read_rows(&TableName::widgets())
                            .await
                            .expect("read after failed write")
                    ),
                    both
                );

                let missing = TableName::new("missing").expect("table");
                let error = store.read_rows(&missing).await.expect_err("missing");
                assert_eq!(error.code, StoreCode::NotFound);
                let error = store
                    .write_rows(&missing, &[])
                    .await
                    .expect_err("missing write");
                assert_eq!(error.code, StoreCode::NotFound);

                let too_many = vec![row(VALID_ROW); $schema::MAX_PAIRING_ROWS + 1];
                let error = store
                    .write_rows(&TableName::widgets(), &too_many)
                    .await
                    .expect_err("batch");
                assert_eq!(error.code, StoreCode::Query);
                assert_eq!(
                    sorted_rows(
                        store
                            .read_rows(&TableName::widgets())
                            .await
                            .expect("read after oversized batch")
                    ),
                    both
                );

                let huge = RowRecord {
                    table: TableName::widgets(),
                    payload: vec![b'x'; $schema::MAX_ROW_PAYLOAD_BYTES + 1],
                };
                let error = store
                    .write_rows(&TableName::widgets(), &[huge])
                    .await
                    .expect_err("payload");
                assert_eq!(error.code, StoreCode::Query);
                assert_eq!(
                    sorted_rows(
                        store
                            .read_rows(&TableName::widgets())
                            .await
                            .expect("read after oversized payload")
                    ),
                    both
                );
            }
        }
    };
}
