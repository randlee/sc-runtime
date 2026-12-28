use hexide_testing::HANG_GUARD;
use monty_invoke::MontyInvoker;
use monty_types::ResourceLimits;
use sc_command::OpName;
use sc_script::{Script, ScriptEndpoint, ScriptError, monty::MontyRunner};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

struct Source(PathBuf);

impl Source {
    fn new(text: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let dir = std::env::temp_dir().join(format!(
                "sc-script-monty-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let path = dir.join("endpoint.py");
                    fs::write(&path, text).unwrap();
                    return Self(path);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create test source directory: {error}"),
            }
        }
    }

    fn endpoint(&self) -> ScriptEndpoint {
        ScriptEndpoint::new(
            OpName::new("example.script").unwrap(),
            Script::Monty(self.0.clone()),
        )
        .timeout(HANG_GUARD)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
    }
}

async fn call(
    runner: &MontyRunner,
    ep: &ScriptEndpoint,
    input: Value,
) -> Result<Value, sc_error::Error> {
    tokio::time::timeout(HANG_GUARD, runner.call(ep, input, CancellationToken::new()))
        .await
        .expect("Monty call hung")
}

#[tokio::test]
async fn final_expression_preserves_json_values_and_current_source() {
    let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
    let source = Source::new("{'greeting': 'hi ' + input['name']}");
    assert_eq!(
        call(&runner, &source.endpoint(), json!({"name": "Ada"}))
            .await
            .unwrap(),
        json!({"greeting": "hi Ada"})
    );
    for (text, expected) in [
        ("None", json!(null)),
        ("[1, 'two']", json!([1, "two"])),
        ("7", json!(7)),
    ] {
        fs::write(&source.0, text).unwrap();
        assert_eq!(
            call(&runner, &source.endpoint(), json!({})).await.unwrap(),
            expected
        );
    }
}

#[tokio::test]
async fn app_host_reads_live_data_between_calls() {
    let cache = Arc::new(RwLock::new(json!("first")));
    let shared = cache.clone();
    let invoker = MontyInvoker::new(Default::default())
        .with_async_host_fn("cache_get", move |_, _| {
            let value = shared.read().unwrap().clone();
            Box::pin(async move { Ok(value) })
        })
        .unwrap();
    let runner = MontyRunner::new(invoker);
    let source = Source::new("cache_get(input)");
    assert_eq!(
        call(&runner, &source.endpoint(), json!({})).await.unwrap(),
        json!("first")
    );
    *cache.write().unwrap() = json!("second");
    assert_eq!(
        call(&runner, &source.endpoint(), json!({})).await.unwrap(),
        json!("second")
    );
}

#[tokio::test]
async fn pure_compute_loop_uses_the_invokers_controlled_timeout() {
    let limits = ResourceLimits::default().max_turn_duration(Duration::ZERO);
    let runner = MontyRunner::new(MontyInvoker::new(limits));
    let source = Source::new("while True:\n    pass");
    assert!(matches!(
        call(&runner, &source.endpoint(), json!({})).await,
        Err(e) if e.code() == monty_invoke::codes::TIMED_OUT
    ));
}

#[tokio::test]
async fn missing_source_unknown_host_and_script_exception_are_typed() {
    let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
    let source = Source::new("unregistered_cache(input)");
    let error = call(&runner, &source.endpoint(), json!({}))
        .await
        .unwrap_err();
    assert!(
        error.code().wire() == "INVOKE.INVALID_SPEC"
            && error.message().contains("unregistered_cache"),
        "{error}"
    );
    for expression in ["1 / 0", r#"raise ValueError("x")"#] {
        fs::write(&source.0, expression).unwrap();
        assert!(matches!(
            call(&runner, &source.endpoint(), json!({})).await,
            Err(e) if e.code().wire() == "INVOKE.PANICKED"
        ));
    }
    fs::remove_file(&source.0).unwrap();
    let missing = call(&runner, &source.endpoint(), json!({}))
        .await
        .unwrap_err();
    assert!(
        matches!(ScriptError::of(&missing), Some(ScriptError::Source { path, .. }) if path == source.0.display().to_string())
    );
    assert_eq!(missing.class(), sc_error::standard::IO);
    let cause = std::error::Error::source(&missing).unwrap();
    assert_eq!(
        cause.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::NotFound
    );
}

struct Dropped(Arc<AtomicBool>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct Gate {
    entered: mpsc::UnboundedReceiver<()>,
    release: Arc<Semaphore>,
    calls: Arc<AtomicUsize>,
    dropped: Arc<AtomicBool>,
}

fn gated_runner() -> (MontyRunner, Gate) {
    let (entered, events) = mpsc::unbounded_channel();
    let gate = Gate {
        entered: events,
        release: Arc::new(Semaphore::new(0)),
        calls: Arc::new(AtomicUsize::new(0)),
        dropped: Arc::new(AtomicBool::new(false)),
    };
    let (release, calls, dropped) = (
        gate.release.clone(),
        gate.calls.clone(),
        gate.dropped.clone(),
    );
    let invoker = MontyInvoker::new(Default::default())
        .with_async_host_fn("hold", move |_, _| {
            let (release, calls, dropped, entered) = (
                release.clone(),
                calls.clone(),
                dropped.clone(),
                entered.clone(),
            );
            Box::pin(async move {
                let _dropped = Dropped(dropped);
                calls.fetch_add(1, Ordering::SeqCst);
                entered.send(()).unwrap();
                release.acquire().await.unwrap().forget();
                Ok(json!(null))
            })
        })
        .unwrap();
    (MontyRunner::new(invoker), gate)
}

#[tokio::test]
async fn already_cancelled_call_never_enters_the_host() {
    let (runner, gate) = gated_runner();
    let source = Source::new("hold(input)");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = tokio::time::timeout(
        HANG_GUARD,
        runner.call(&source.endpoint(), json!({}), cancel),
    )
    .await
    .expect("pre-cancelled call hung");
    assert!(matches!(result, Err(e) if e.code() == monty_invoke::codes::CANCELLED));
    assert_eq!(gate.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn wrong_endpoint_kind_is_invalid_input() {
    let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
    let endpoint = ScriptEndpoint::new(
        OpName::new("example.wrong").unwrap(),
        Script::Python(PathBuf::new()),
    );
    let error = runner
        .call(&endpoint, json!({}), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(ScriptError::of(&error), Some(ScriptError::InvalidInput {}));
    assert_eq!(error.class(), sc_error::standard::ARGUMENT);
}

#[tokio::test]
async fn caller_cancellation_drops_the_held_host_future() {
    let (runner, mut gate) = gated_runner();
    let source = Source::new("hold(input)");
    let endpoint = source.endpoint();
    let cancel = CancellationToken::new();
    let invocation = runner.call(&endpoint, json!({}), cancel.clone());
    tokio::pin!(invocation);
    tokio::time::timeout(HANG_GUARD, async {
        tokio::select! {
            result = &mut invocation => panic!("call finished before host entered: {result:?}"),
            entered = gate.entered.recv() => assert_eq!(entered, Some(())),
        }
        cancel.cancel();
        assert!(matches!(invocation.await, Err(e) if e.code() == monty_invoke::codes::CANCELLED));
    })
    .await
    .expect("cancellation test hung");
    assert!(gate.dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn dropping_call_prevents_the_second_host_call() {
    let (runner, mut gate) = gated_runner();
    let source = Source::new("hold(input)\nhold(input)");
    let endpoint = source.endpoint();
    let mut invocation = Box::pin(runner.call(&endpoint, json!({}), CancellationToken::new()));
    tokio::time::timeout(HANG_GUARD, async {
        tokio::select! {
            result = &mut invocation => panic!("call finished before host entered: {result:?}"),
            entered = gate.entered.recv() => assert_eq!(entered, Some(())),
        }
    })
    .await
    .expect("host entry hung");
    drop(invocation);
    gate.release.add_permits(1);
    tokio::time::timeout(HANG_GUARD, runner.shutdown())
        .await
        .expect("shutdown hung");
    assert!(gate.dropped.load(Ordering::SeqCst));
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn shutdown_waits_for_host_drop_and_refuses_later_calls() {
    let (runner, mut gate) = gated_runner();
    let source = Source::new("hold(input)");
    let endpoint = source.endpoint();
    let invocation = runner.call(&endpoint, json!({}), CancellationToken::new());
    tokio::pin!(invocation);
    tokio::time::timeout(HANG_GUARD, async {
        tokio::select! {
            result = &mut invocation => panic!("call finished before host entered: {result:?}"),
            entered = gate.entered.recv() => assert_eq!(entered, Some(())),
        }
        let shutdown = async {
            runner.shutdown().await;
            assert!(
                gate.dropped.load(Ordering::SeqCst),
                "shutdown returned before host stopped"
            );
        };
        let ((), result) = tokio::join!(shutdown, invocation);
        assert!(matches!(result, Err(e) if e.code() == monty_invoke::codes::CANCELLED));
    })
    .await
    .expect("shutdown test hung");
    assert!(matches!(
        call(&runner, &endpoint, json!({})).await,
        Err(e) if ScriptError::of(&e) == Some(ScriptError::ShutDown {})
    ));
}

#[tokio::test(start_paused = true)]
async fn invocation_deadline_uses_the_endpoint_timeout() {
    let seen = Arc::new(std::sync::Mutex::new(None));
    let record = seen.clone();
    let invoker = MontyInvoker::new(Default::default())
        .with_async_host_fn("probe", move |ctx, value| {
            *record.lock().unwrap() = Some(ctx.deadline);
            Box::pin(async move { Ok(value) })
        })
        .unwrap();
    let runner = MontyRunner::new(invoker);
    let source = Source::new("probe(1)");
    let endpoint = ScriptEndpoint::new(
        OpName::new("example.script").unwrap(),
        Script::Monty(source.0.clone()),
    );
    let timeout = Duration::from_secs(37);
    let endpoint = endpoint.timeout(timeout);
    let start = tokio::time::Instant::now();
    runner
        .call(&endpoint, json!({}), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(start + timeout));
}

#[tokio::test]
async fn timeout_above_invoker_cap_is_clamped() {
    let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
    let source = Source::new("input");
    let zero = source.endpoint().timeout(Duration::ZERO);
    assert!(matches!(
        call(&runner, &zero, json!(1)).await,
        Err(e) if e.code() == monty_invoke::codes::TIMED_OUT
    ));
    let too_long = source.endpoint().timeout(Duration::MAX);
    assert_eq!(call(&runner, &too_long, json!(1)).await.unwrap(), json!(1));
}
