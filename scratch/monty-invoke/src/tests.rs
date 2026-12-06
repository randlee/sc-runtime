#![cfg(test)]
use super::*;
use sc_invoke::{Env, Job};
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn job(source: &str) -> Job {
    Job {
        kind: sc_invoke::JobKind::new("monty").unwrap(),
        spec: json!({"source": source}),
        timeout: Duration::from_secs(60),
    }
}
fn call(
    invoker: &MontyInvoker,
    source: &str,
    input: Value,
) -> Result<sc_invoke::Output, InvokeError> {
    invoker.execute(&job(source), &input, &Env::new(), &CancellationToken::new())
}
#[test]
fn minv_0001_input_and_output_are_real_monty_values() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    assert_eq!(
        call(&invoker, "[{'n': input['a'] + 1}]", json!({"a": 1})).unwrap(),
        vec![json!({"n": 2})]
    );
    assert_eq!(
        call(&invoker, "[{}, 1]", json!({})).unwrap_err().kind,
        ErrorKind::BadOutput { line: 2 }
    );
    assert_eq!(
        call(&invoker, "raise ValueError('broken')", json!({}))
            .unwrap_err()
            .kind,
        ErrorKind::Panicked
    );
}
#[test]
fn minv_0002_compile_once_across_invoker_instances_including_failures() {
    let source = "[{'compile_count_unique_test': input}]";
    for _ in 0..100 {
        call(
            &MontyInvoker::new(ResourceLimits::default()),
            source,
            json!(1),
        )
        .unwrap();
    }
    let hash: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    assert_eq!(compile_counts().lock().unwrap().get(&hash), Some(&1));
    let broken = "def syntax_unique_test(";
    for _ in 0..2 {
        assert!(
            call(
                &MontyInvoker::new(ResourceLimits::default()),
                broken,
                json!({})
            )
            .is_err()
        );
    }
    let hash: [u8; 32] = Sha256::digest(broken.as_bytes()).into();
    assert_eq!(compile_counts().lock().unwrap().get(&hash), Some(&1));
}
#[test]
fn minv_0003_registered_hosts_are_allowed_unknown_names_and_os_are_denied() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn("echo", Arc::new(Ok))
        .unwrap();
    assert_eq!(
        call(&invoker, "[echo(input)]", json!({"a": 1})).unwrap(),
        vec![json!({"a": 1})]
    );
    let error = call(&invoker, "[rm(input)]", json!({})).unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidSpec);
    assert!(error.message.contains("rm"));
    assert_eq!(
        call(&invoker, "open('/tmp/monty-denied')", json!({}))
            .unwrap_err()
            .kind,
        ErrorKind::InvalidSpec
    );
    assert!(
        MontyInvoker::new(ResourceLimits::default())
            .with_host_fn("input", Arc::new(Ok))
            .is_err()
    );
}
#[test]
fn minv_0004_host_checkpoint_cancel_returns_after_host_finishes() {
    let token = CancellationToken::new();
    let callback_token = token.clone();
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn(
            "cancel_here",
            Arc::new(move |_| {
                callback_token.cancel();
                Ok(json!({}))
            }),
        )
        .unwrap();
    let error = invoker
        .execute(
            &job("while True:\n    cancel_here(input)"),
            &json!({}),
            &Env::new(),
            &token,
        )
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
}
#[test]
fn host_panics_are_failed_runs_and_messages_are_bounded() {
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn("panic_here", Arc::new(|_| panic!("{}", "界".repeat(4000))))
        .unwrap();
    let error = call(&invoker, "[panic_here(input)]", json!({})).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Panicked);
    assert!(error.message.len() <= 4096);
    assert!(std::str::from_utf8(error.message.as_bytes()).is_ok());
}
#[test]
fn explicit_environment_and_json_integer_boundaries_are_preserved() {
    let invoker = MontyInvoker::new(ResourceLimits::default());
    let mut env = Env::new();
    env.insert("PUBLIC".into(), "value".into());
    let output = invoker
        .execute(
            &job("import os\n[dict(os.environ)]"),
            &json!({}),
            &env,
            &CancellationToken::new(),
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
#[cfg(feature = "async")]
#[tokio::test]
async fn minv_0001_async_dyn_invoker_calls_the_real_engine() {
    let invoker: Box<dyn sc_invoke::Invoker> =
        Box::new(MontyInvoker::new(ResourceLimits::default()));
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
#[cfg(feature = "sync")]
#[test]
fn minv_0001_sync_dyn_invoker_calls_the_real_engine() {
    let invoker: Box<dyn sc_invoke::sync::Invoker> =
        Box::new(MontyInvoker::new(ResourceLimits::default()));
    assert!(invoker.validate(&json!({"source": "[input]"})).is_ok());
    let output = invoker
        .invoke(
            &job("[input]"),
            &json!({"sync": true}),
            &Env::new(),
            CancellationToken::new(),
        )
        .unwrap();
    assert_eq!(output, vec![json!({"sync": true})]);
}
