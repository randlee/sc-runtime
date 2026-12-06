#![cfg(feature = "sync")]
use sc_invoke::{
    Env, ErrorKind, Job, JobKind,
    sync::{Invokers, ProcessInvoker},
};
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
#[test]
fn blocking_process_runs_and_rejects_duplicate_and_bad_output() {
    let mut registry = Invokers::new();
    registry.register(Box::new(ProcessInvoker)).unwrap();
    assert_eq!(
        registry
            .register(Box::new(ProcessInvoker))
            .unwrap_err()
            .kind,
        ErrorKind::DuplicateKind
    );
    let job = Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": ["python3", "-c", "print('{}')"]}),
        timeout: Duration::from_secs(1800),
    };
    let invoker = registry.get(&job.kind).unwrap();
    assert_eq!(
        invoker
            .invoke(&job, &json!(null), &Env::new(), CancellationToken::new())
            .unwrap(),
        vec![json!({})]
    );
    let job = Job {
        spec: json!({"argv": ["python3", "-c", "print('oops')"]}),
        ..job
    };
    assert_eq!(
        invoker
            .invoke(&job, &json!(null), &Env::new(), CancellationToken::new())
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { line: 1 }
    );
}
