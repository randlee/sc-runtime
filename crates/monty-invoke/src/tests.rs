#![cfg(test)]
use super::*;
use hexide_testing::{HANG_GUARD, await_guarded};
use sc_invoke::{Env, Invoker, Job};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ErrorKind {
    InvalidSpec,
    BadOutput { item: usize },
    Panicked,
    TimedOut,
    Cancelled,
}
pub(super) trait ErrorKindExt {
    fn kind(&self) -> ErrorKind;
}
impl ErrorKindExt for Error {
    fn kind(&self) -> ErrorKind {
        match sc_invoke::InvokeError::of(self) {
            Some(sc_invoke::InvokeError::InvalidSpec { .. }) => ErrorKind::InvalidSpec,
            Some(sc_invoke::InvokeError::BadOutput { item, .. }) => ErrorKind::BadOutput { item },
            Some(sc_invoke::InvokeError::Panicked { .. }) => ErrorKind::Panicked,
            Some(sc_invoke::InvokeError::TimedOut { .. }) => ErrorKind::TimedOut,
            Some(sc_invoke::InvokeError::Cancelled { .. }) => ErrorKind::Cancelled,
            other => panic!("unexpected invocation error: {other:?}"),
        }
    }
}

pub(super) struct DropFlag(pub(super) Arc<AtomicBool>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn job(source: &str) -> Job {
    Job {
        kind: sc_invoke::JobKind::new("monty").unwrap(),
        spec: json!({"source": source}),
        timeout: HANG_GUARD,
    }
}
fn call(invoker: &MontyInvoker, source: &str, input: Value) -> Result<sc_invoke::Output, Error> {
    invoker.state.execute_at(
        &job(source),
        &input,
        &Env::new(),
        &CancellationToken::new(),
        Instant::now() + HANG_GUARD,
    )
}
#[test]
fn validation_compiles_and_reuses_success() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let valid = "[input]";
    invoker.validate(&json!({"source": valid})).unwrap();
    assert_eq!(call(&invoker, valid, json!({})).unwrap(), vec![json!({})]);
    assert_eq!(invoker.state.compiles.load(Ordering::Relaxed), 1);

    for _ in 0..2 {
        assert_eq!(
            invoker
                .validate(&json!({"source": "def invalid_source("}))
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidSpec
        );
    }
    assert_eq!(invoker.state.compiles.load(Ordering::Relaxed), 2);
}
#[test]
fn minv_0001_input_final_expression_shape_and_script_exception() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    assert_eq!(
        call(&invoker, "[{'n': input['a'] + 1}]", json!({"a": 1})).unwrap(),
        vec![json!({"n": 2})]
    );
    assert_eq!(
        call(&invoker, "[{'n': 1}, {'n': 2}]", json!({})).unwrap(),
        vec![json!({"n": 1}), json!({"n": 2})]
    );
    assert_eq!(
        call(&invoker, "5", json!({})).unwrap_err().kind(),
        ErrorKind::BadOutput { item: 0 }
    );
    assert_eq!(
        call(&invoker, "[{}, 3]", json!({})).unwrap_err().kind(),
        ErrorKind::BadOutput { item: 2 }
    );
    let error = call(&invoker, "raise ValueError('script failure')", json!({})).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Panicked);
    assert!(error.message().contains("script failure"));
    assert!(
        !error
            .message()
            .starts_with("script panicked: runtime panic:")
    );
}
// REQ-MINV-0008: a real Monty exception carries the shared invocation code.
#[tokio::test]
async fn minv_0008_script_exception_returns_panicked_code() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let error = invoker
        .invoke_value(
            &job("raise ValueError('x')"),
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), sc_invoke::codes::PANICKED);
    assert!(error.message().contains("ValueError: x"));
}

// REQ-MINV-0008: the public value path returns the shared timeout code.
#[tokio::test(start_paused = true)]
async fn minv_0008_invoke_value_returns_timed_out_code() {
    let (sender, entered) = tokio::sync::oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("wait", move |_, _| {
            let sender = sender.lock().unwrap().take().unwrap();
            Box::pin(async move {
                sender.send(()).unwrap();
                std::future::pending().await
            })
        })
        .unwrap();
    let mut schedule = job("wait(input)");
    schedule.timeout = Duration::from_secs(3600);
    let input = json!({});
    let env = Env::new();
    let invocation = invoker.invoke_value(&schedule, &input, &env, CancellationToken::new());
    tokio::pin!(invocation);
    tokio::select! {
        ready = entered => ready.unwrap(),
        result = &mut invocation => panic!("host did not suspend: {result:?}"),
    }
    tokio::time::advance(schedule.timeout + Duration::from_nanos(1)).await;
    assert_eq!(
        invocation.await.unwrap_err().code(),
        sc_invoke::codes::TIMED_OUT
    );
}

#[tokio::test]
async fn invoke_value_returns_any_json_final_expression() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let value = |source: &'static str, input: Value| {
        let invoker = &invoker;
        async move {
            invoker
                .invoke_value(&job(source), &input, &Env::new(), CancellationToken::new())
                .await
        }
    };
    assert_eq!(
        value("{'n': input['a'] + 1}", json!({"a": 1}))
            .await
            .unwrap(),
        json!({"n": 2})
    );
    assert_eq!(value("5", json!({})).await.unwrap(), json!(5));
    assert_eq!(value("None", json!({})).await.unwrap(), Value::Null);
    assert_eq!(value("[1, 'x']", json!({})).await.unwrap(), json!([1, "x"]));
    let oversized = json!("x".repeat(sc_invoke::MAX_OUTPUT_BYTES));
    assert_eq!(
        value("input", oversized).await.unwrap_err().kind(),
        ErrorKind::BadOutput { item: 0 }
    );
    assert_eq!(
        value("len", json!({})).await.unwrap_err().kind(),
        ErrorKind::BadOutput { item: 0 }
    );
    // The Invoker path still requires a list of objects.
    assert_eq!(
        invoker
            .invoke(&job("5"), &json!({}), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::BadOutput { item: 0 }
    );
}
#[test]
fn minv_0001_script_timeout_exception_is_a_panicked_run() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn("echo", Arc::new(|_, value| Ok(value)))
        .unwrap();
    for source in [
        "raise TimeoutError('script failure')",
        "echo(input)\nraise TimeoutError('script failure')",
        "import os\nos.getenv('PUBLIC')\nraise TimeoutError('script failure')",
    ] {
        let mut schedule = job(source);
        schedule.timeout = Duration::from_secs(3600);
        let error = invoker
            .state
            .execute_at(
                &schedule,
                &json!({}),
                &Env::new(),
                &CancellationToken::new(),
                Instant::now() + schedule.timeout,
            )
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Panicked, "{source}");
        assert!(error.message().ends_with("TimeoutError: script failure"));
    }
}
#[test]
fn minv_0001_json_encoding_limit_is_shared_with_sc_invoke() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let empty_bytes = serde_json::to_vec(&json!([{"text": ""}])).unwrap().len();
    let exact = json!({"text": "x".repeat(sc_invoke::MAX_OUTPUT_BYTES - empty_bytes)});
    assert_eq!(
        call(&invoker, "[input]", exact.clone()).unwrap(),
        vec![exact]
    );
    let oversized = json!({"text": "x".repeat(sc_invoke::MAX_OUTPUT_BYTES - empty_bytes + 1)});
    assert_eq!(
        call(&invoker, "[input]", oversized).unwrap_err().kind(),
        ErrorKind::BadOutput { item: 0 }
    );
    let escaped = json!({"text": "\n".repeat(sc_invoke::MAX_OUTPUT_BYTES / 2)});
    assert_eq!(
        call(&invoker, "[input]", escaped).unwrap_err().kind(),
        ErrorKind::BadOutput { item: 0 }
    );
}
#[test]
fn minv_0002_bytecode_cache_belongs_to_each_configured_invoker() {
    let first = MontyInvoker::new(ResourceLimits::default());
    let second = MontyInvoker::new(ResourceLimits::default());
    let source = "[{'cached': input}]";
    for _ in 0..100 {
        call(&first, source, json!(1)).unwrap();
    }
    assert_eq!(first.state.compiles.load(Ordering::Relaxed), 1);
    assert_eq!(second.state.compiles.load(Ordering::Relaxed), 0);
    call(&second, source, json!(2)).unwrap();
    assert_eq!(second.state.compiles.load(Ordering::Relaxed), 1);
    assert!(!Arc::ptr_eq(&first.state, &second.state));
    let broken = "def invalid_source(";
    for _ in 0..2 {
        assert!(call(&first, broken, json!({})).is_err());
    }
    assert_eq!(first.state.compiles.load(Ordering::Relaxed), 2);
    let hash: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    assert!(first.state.cache.lock().unwrap().contains_key(&hash));
}
#[test]
fn minv_0002_each_call_has_a_fresh_heap_and_no_previous_global() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let source = "if input:\n    private_marker = 7\n[{'value': private_marker}]";
    assert_eq!(
        call(&invoker, source, json!(true)).unwrap(),
        vec![json!({"value": 7})]
    );
    let absent = call(&invoker, source, json!(false)).unwrap_err();
    assert!(absent.message().contains("private_marker"));
    assert_eq!(invoker.state.compiles.load(Ordering::Relaxed), 1);
}
#[test]
fn minv_0003_registered_hosts_unknown_names_and_os_denial() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn("echo", Arc::new(|_, value| Ok(value)))
        .unwrap();
    assert_eq!(
        call(&invoker, "[echo(input)]", json!({"a": 1})).unwrap(),
        vec![json!({"a": 1})]
    );
    let error = call(&invoker, "[rm(input)]", json!({})).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidSpec);
    assert!(error.message().contains("rm"));
    assert_eq!(
        call(&invoker, "open('/tmp/monty-denied')", json!({}))
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidSpec
    );
    assert!(
        MontyInvoker::new(ResourceLimits::default())
            .with_host_fn("input", Arc::new(|_, value| Ok(value)))
            .is_err()
    );
}
#[test]
fn minv_0003_builtin_host_names_reach_callbacks_after_validation() {
    for name in ["len", "str", "list", "ValueError"] {
        for validate_first in [false, true] {
            let invoker = MontyInvoker::new(ResourceLimits::default());
            let source = format!("[{{'result': {name}(input)}}]");
            if validate_first {
                invoker.validate(&json!({"source": source})).unwrap();
            }
            let invoker = invoker
                .with_host_fn(
                    name,
                    Arc::new(|_, input| {
                        assert_eq!(input, json!({"a": 1}));
                        Ok(json!(99))
                    }),
                )
                .unwrap();
            assert_eq!(
                call(&invoker, &source, json!({"a": 1})).unwrap(),
                vec![json!({"result": 99})],
                "{name}, validate_first={validate_first}"
            );
        }
    }
}
#[test]
fn minv_0003_host_context_preserves_exact_start_deadline_and_environment_across_resumes() {
    let started = Instant::now();
    let env = Env::from([("PUBLIC".into(), "value".into())]);
    let expected_env = env.clone();
    let schedule = job("probe(input)\n[probe(input)]");
    let expected_deadline = started + schedule.timeout;
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "probe",
            Arc::new(move |ctx, value| {
                assert_eq!(ctx.env, &expected_env);
                assert_eq!(ctx.deadline, expected_deadline);
                assert!(!ctx.cancel.is_cancelled());
                Ok(value)
            }),
        )
        .unwrap();
    assert_eq!(
        invoker
            .state
            .execute_at(
                &schedule,
                &json!({"ok": true}),
                &env,
                &CancellationToken::new(),
                engine::deadline_at(started, schedule.timeout).unwrap(),
            )
            .unwrap(),
        vec![json!({"ok": true})]
    );
}
#[test]
fn minv_0004_host_checkpoint_cancels_the_actual_infinite_host_loop() {
    let token = CancellationToken::new();
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "cancel_here",
            Arc::new(|ctx, _| {
                ctx.cancel.cancel();
                Ok(json!({}))
            }),
        )
        .unwrap();
    let error = invoker
        .state
        .execute_at(
            &job("while True:\n    cancel_here(input)"),
            &json!({}),
            &Env::new(),
            &token,
            Instant::now() + HANG_GUARD,
        )
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Cancelled);
    assert!(token.is_cancelled());
}
#[test]
fn minv_0004_zero_turn_budget_forces_the_actual_vm_timeout_branch() {
    let invoker = MontyInvoker::new(ResourceLimits::default().max_turn_duration(Duration::ZERO));
    let spin = job("while True:\n    pass");
    invoker.state.compiled("while True:\n    pass").unwrap();
    let error = invoker
        .state
        .execute_at(
            &spin,
            &json!({}),
            &Env::new(),
            &CancellationToken::new(),
            Instant::now() + HANG_GUARD,
        )
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    assert!(
        error.message().contains("turn time limit exceeded"),
        "{}",
        error.message()
    );
    assert_ne!(error.message(), "Monty invocation timed out");
}
#[test]
fn minv_0004_sub_millisecond_timeout_is_invalid() {
    let error = engine::deadline_at(Instant::now(), Duration::ZERO).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidSpec);
}
#[tokio::test]
async fn minv_0004_expired_deadline_stops_before_compilation() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let mut schedule = job("while True:\n    pass");
    schedule.timeout = Duration::from_millis(1);
    let deadline = Instant::now();
    let error = await_guarded(
        invoker.invoke_started(
            &schedule,
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
            deadline,
        ),
        &deadline,
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    assert_eq!(invoker.state.compiles.load(Ordering::Relaxed), 0);
}

#[test]
fn minv_0004_invalid_timeout_is_rejected_before_deadline_arithmetic() {
    for timeout in [Duration::ZERO, Duration::MAX] {
        let error = engine::deadline_at(Instant::now(), timeout).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidSpec);
    }
}

#[tokio::test]
async fn minv_0004_waiting_before_engine_entry_does_not_restart_deadline() {
    let observed = Arc::new(std::sync::Mutex::new(None));
    let recorded = Arc::clone(&observed);
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "probe",
            Arc::new(move |ctx, value| {
                *recorded.lock().unwrap() = Some(ctx.deadline);
                Ok(value)
            }),
        )
        .unwrap();
    let mut schedule = job("[probe(input)]");
    schedule.timeout = Duration::from_secs(86_400);
    // The supplied deadline is deliberately earlier than a fresh full budget.
    let deadline = Instant::now() + HANG_GUARD;
    let result = await_guarded(
        invoker.invoke_started(
            &schedule,
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
            deadline,
        ),
        &deadline,
    )
    .await
    .unwrap();
    assert_eq!(result, json!([{}]));
    assert_eq!(*observed.lock().unwrap(), Some(deadline));
}
#[tokio::test]
async fn host_panics_are_failed_runs_and_messages_are_bounded() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "panic_here",
            Arc::new(|_, _| panic!("{}", "界".repeat(4000))),
        )
        .unwrap();
    let error = invoker
        .invoke(
            &job("[panic_here(input)]"),
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Panicked);
    assert!(
        error
            .message()
            .starts_with("script panicked: runtime panic:")
    );
    assert!(error.message().len() <= 4096);
}

#[tokio::test]
async fn public_invocation_boundaries_bound_host_errors_and_keep_context() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "fail",
            Arc::new(|_, _| {
                Err(Error::internal("界".repeat(2000))
                    .with_field("context", "retained")
                    .with_hint("retry")
                    .with_source(std::io::Error::other("source retained")))
            }),
        )
        .unwrap();
    let schedule = job("[fail(input)]");
    let input = json!({});
    let env = Env::new();
    let original = Error::internal("界".repeat(2000)).message().into_owned();
    let expected = &original[..original.floor_char_boundary(4096)];
    for error in [
        invoker
            .invoke(&schedule, &input, &env, CancellationToken::new())
            .await
            .unwrap_err(),
        invoker
            .invoke_value(&schedule, &input, &env, CancellationToken::new())
            .await
            .unwrap_err(),
    ] {
        assert_eq!(error.code(), sc_error::standard::ERR_INTERNAL);
        assert_eq!(error.message(), expected);
        let fields = error.fields();
        assert!(
            fields.details.iter().any(
                |(key, value)| *key == "context" && *value == sc_error::Field::from("retained")
            )
        );
        assert!(fields.hints.iter().any(|hint| hint == "retry"));
        assert_eq!(
            std::error::Error::source(&error).unwrap().to_string(),
            "source retained"
        );
    }
    let asynchronous = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("fail", |_, _| {
            Box::pin(async {
                Err(Error::internal("界".repeat(2000)).with_field("context", "async"))
            })
        })
        .unwrap();
    let error = asynchronous
        .invoke_value(&schedule, &input, &env, CancellationToken::new())
        .await
        .unwrap_err();
    assert!(error.message().len() <= 4096);
    assert!(
        error
            .fields()
            .details
            .iter()
            .any(|(key, value)| *key == "context" && *value == sc_error::Field::from("async"))
    );
    assert!(
        invoker
            .validate(&json!({"source": null}))
            .unwrap_err()
            .message()
            .len()
            <= 4096
    );
}
#[test]
fn explicit_environment_and_json_integer_boundaries_are_preserved() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let env = Env::from([("PUBLIC".into(), "value".into())]);
    let output = invoker
        .state
        .execute_at(
            &job("import os\n[dict(os.environ)]"),
            &json!({}),
            &env,
            &CancellationToken::new(),
            Instant::now() + HANG_GUARD,
        )
        .unwrap();
    assert_eq!(output, vec![json!({"PUBLIC": "value"})]);
    assert_eq!(
        call(
            &invoker,
            "[input]",
            json!({"high": u64::MAX, "low": i64::MIN})
        )
        .unwrap(),
        vec![json!({"high": u64::MAX, "low": i64::MIN})]
    );
}
#[tokio::test]
async fn minv_0001_dyn_invoker_calls_the_real_engine() {
    let invoker: Box<dyn Invoker> = Box::new(MontyInvoker::new(ResourceLimits::default()));
    assert_eq!(invoker.kind().as_str(), "monty");
    assert!(invoker.validate(&json!({"source": "[input]"})).is_ok());
    assert!(invoker.validate(&json!({"source": 7})).is_err());
    let output = invoker
        .invoke(
            &job("[input]"),
            &json!({"dyn": true}),
            &Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(output, vec![json!({"dyn": true})]);
}

#[tokio::test(start_paused = true)]
async fn host_deadline_is_start_plus_timeout_on_the_tokio_clock() {
    let start = Instant::now();
    let seen = Arc::new(std::sync::Mutex::new(None));
    let record = seen.clone();
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("probe", move |ctx, value| {
            *record.lock().unwrap() = Some(ctx.deadline);
            Box::pin(async move { Ok(value) })
        })
        .unwrap();
    let mut schedule = job("probe(1)");
    schedule.timeout = Duration::from_secs(10);
    invoker
        .invoke_value(&schedule, &json!({}), &Env::new(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(start + Duration::from_secs(10)));
}
#[tokio::test]
async fn minv_0003_async_and_sync_hosts_share_context_and_resume() {
    let before = Instant::now();
    let env = Env::from([("PUBLIC".into(), "yes".into())]);
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("fetch", move |ctx, value| {
            Box::pin(async move {
                assert_eq!(ctx.env.get("PUBLIC").map(String::as_str), Some("yes"));
                assert!(ctx.deadline > before);
                Ok(value)
            })
        })
        .unwrap()
        .with_host_fn("echo", Arc::new(|_, value| Ok(value)))
        .unwrap();
    let out = invoker
        .invoke(
            &job("[echo(fetch(input))]"),
            &json!({"n": 1}),
            &env,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out, vec![json!({"n": 1})]);
}

#[tokio::test]
async fn minv_0004_invoker_cancels_and_drops_pending_async_host() {
    let dropped = Arc::new(AtomicBool::new(false));
    let flag = dropped.clone();
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("wait", move |ctx, _| {
            let guard = DropFlag(flag.clone());
            Box::pin(async move {
                let _guard = guard;
                ctx.cancel.cancel();
                std::future::pending().await
            })
        })
        .unwrap();
    let failure = invoker
        .invoke(
            &job("[wait(input)]"),
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(failure.kind(), ErrorKind::Cancelled);
    assert!(dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn async_host_panic_is_a_failed_run() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("panic_here", |_, _| {
            Box::pin(async { panic!("async host panic") })
        })
        .unwrap();
    let failure = invoker
        .invoke(
            &job("[panic_here(input)]"),
            &json!({}),
            &Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(failure.kind(), ErrorKind::Panicked);
    assert!(
        failure
            .message()
            .starts_with("script panicked: runtime panic:")
    );
}

#[tokio::test]
async fn minv_0004_invoker_times_out_and_drops_pending_async_host() {
    let dropped = Arc::new(AtomicBool::new(false));
    let flag = dropped.clone();
    let (sender, entered) = tokio::sync::oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_async_host_fn("wait", move |_, _| {
            let guard = DropFlag(flag.clone());
            let sender = sender.lock().unwrap().take().unwrap();
            Box::pin(async move {
                let _guard = guard;
                sender.send(()).unwrap();
                std::future::pending().await
            })
        })
        .unwrap();
    let mut schedule = job("[wait(input)]");
    schedule.timeout = Duration::from_secs(3600);
    let input = json!({});
    let env = Env::new();
    let invocation = invoker.invoke(&schedule, &input, &env, CancellationToken::new());
    tokio::pin!(invocation);
    tokio::select! {
        ready = entered => ready.unwrap(),
        result = &mut invocation => panic!("host did not suspend: {result:?}"),
    }
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(3600)).await;
    assert_eq!(invocation.await.unwrap_err().kind(), ErrorKind::TimedOut);
    assert!(dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn registry_resolves_environment_before_monty_host_runs() {
    struct Source;
    impl sc_invoke::EnvSource for Source {
        fn name(&self) -> &str {
            "fixture"
        }
        fn source(&self, _: &std::path::Path) -> Result<Env, Error> {
            Ok(Env::from([
                ("KEY".into(), "source".into()),
                ("BASE".into(), "base".into()),
            ]))
        }
    }
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "read_env",
            Arc::new(|ctx, _| Ok(json!({"key": ctx.env.get("KEY"), "base": ctx.env.get("BASE")}))),
        )
        .unwrap();
    let mut registry = sc_invoke::Invokers::new();
    registry.register(Box::new(invoker)).unwrap();
    registry
        .env_sources_mut()
        .register(Box::new(Source))
        .unwrap();
    let mut job = job("[read_env(input)]");
    let cwd = tempfile::tempdir().unwrap();
    job.spec["cwd"] = json!(cwd.path());
    job.spec["env_source"] = json!("fixture");
    job.spec["env"] = json!({"KEY": "job"});
    let caller = Env::from([("KEY".into(), "caller".into())]);
    assert_eq!(
        registry
            .invoke(&job, &json!({}), &caller, CancellationToken::new())
            .await
            .unwrap(),
        vec![json!({"key":"caller", "base":"base"})]
    );
}
