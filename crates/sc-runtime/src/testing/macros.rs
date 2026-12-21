//! `contract_suite!`: the generic REST contract tests for one app.

/// Generates the generic REST contract tests for one app.
///
/// `harness` names an `async fn() -> RouterHarness` (fresh stores per test).
/// Each case is `{ op, body, expect }`: `op` is the operation name, `body` is a
/// closure from the last successful case's `data` to the request JSON, and
/// `expect` is `ok` or `err("CODE", Kind)` where `Kind` is a variant of
/// `sc_command::ErrorKind`. `absent_paths` lists routes (`{ path: "/ops/x" }`) the build must not
/// register (for example behind a cargo feature). Entries may carry `#[cfg(..)]`.
///
/// The operation list is read from the app's served OpenAPI document, so an
/// operation without a case fails `op_coverage`.
///
/// Generated tests (module `$name`): `envelope_contract`, `op_coverage`,
/// `health_is_liveness`, `openapi_omits_absent`, `malformed_bodies_are_client_errors`,
/// `unknown_path_is_not_found`, `descriptions_are_not_empty`.
#[macro_export]
macro_rules! contract_suite {
    (
        name: $name:ident,
        harness: $harness:path,
        cases: [ $( $(#[$cm:meta])* { op: $op:expr, body: $body:expr, expect: $($expect:tt)+ } ),+ $(,)? ]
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
                        $op,
                        $body,
                        $crate::__contract_expect!($($expect)+),
                    ));
                )+
                cases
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
                    $crate::testing::run_cases(&$harness().await, &cases()).await;
                });
            }

            #[test]
            fn op_coverage() {
                $crate::testing::block_on(async {
                    $crate::testing::check_op_coverage(&$harness().await, &cases()).await;
                });
            }

            #[test]
            fn health_is_liveness() {
                $crate::testing::block_on(async {
                    $crate::testing::check_health(&$harness().await).await;
                });
            }

            #[test]
            fn openapi_omits_absent() {
                $crate::testing::block_on(async {
                    $crate::testing::check_openapi(&$harness().await, &["/health"], &absent()).await;
                });
            }

            #[test]
            fn malformed_bodies_are_client_errors() {
                $crate::testing::block_on(async {
                    $crate::testing::check_malformed_bodies(&$harness().await).await;
                });
            }

            #[test]
            fn unknown_path_is_not_found() {
                $crate::testing::block_on(async {
                    $crate::testing::check_unknown_path(&$harness().await).await;
                });
            }

            #[test]
            fn descriptions_are_not_empty() {
                $crate::testing::block_on(async {
                    $crate::testing::check_descriptions(&$harness().await).await;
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
            kind: ::sc_command::ErrorKind::$kind,
        }
    };
}
