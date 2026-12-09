use sc_cron::{Cron, CronApp, LogLevel, NewSchedule, Schedule};
use sc_invoke::{
    Env, InvokeError, Invoker, Invokers, Job, JobKind, Output, ProcessInvoker, PythonInvoker,
};
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::StorageError;
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
struct App;
#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, _: &Schedule) -> Result<Env, InvokeError> {
        Ok(Env::new())
    }
    async fn on_result(&self, _: &Schedule, _: &Result<Output, InvokeError>) {}
}
fn cron(db: &SharedDb, kind: &str) -> Cron<SharedDb> {
    let invoker: Box<dyn Invoker> = match kind {
        "monty" => Box::new(monty_invoke::MontyInvoker::new(
            monty_types::ResourceLimits::default(),
        )),
        "python" => Box::new(PythonInvoker),
        "process" => Box::new(ProcessInvoker),
        _ => panic!("unknown benchmark kind"),
    };
    let mut invokers = Invokers::new();
    invokers.register(invoker).expect("register invoker");
    Cron::new(db.clone(), Arc::new(invokers), Arc::new(App)).with_log(
        Arc::new(sc_command::observability::NoopCanonicalLog::named_or_default("benchmark")),
        LogLevel::Off,
    )
}
#[tokio::main]
async fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let python_paths: Vec<_> = std::env::split_paths(
        &std::env::var_os("SC_BENCH_PYTHON").unwrap_or_else(|| "/usr/bin/python3".into()),
    )
    .collect();
    let mut cases = vec![("monty", json!({"source":"[{'n': input['n'] + 1}]"}), None)];
    for python in python_paths {
        cases.push((
            "python",
            json!({"script":root.join("hook.py"), "interpreter":python, "args":[]}),
            Some(python),
        ));
    }
    cases.push((
        "process",
        json!({"argv":["/bin/bash",root.join("hook.sh")]}),
        None,
    ));
    let db =
        SharedDb::open_in_memory_with_observability(Arc::new(Observer)).expect("open database");
    db.apply_schema("CREATE TABLE sc_cron_schedules(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, body TEXT NOT NULL)").expect("create schedule table");
    let mut output = Vec::new();
    for (kind, spec, interpreter) in cases {
        let initial = cron(&db, kind);
        let id = initial
            .add(NewSchedule {
                name: kind.into(),
                cron: "@hourly".into(),
                job: Job {
                    kind: JobKind::new(kind).unwrap(),
                    spec,
                    timeout: Duration::from_secs(30),
                },
                input: json!({"n":41}),
            })
            .await
            .expect("add schedule");
        let mut cold = Vec::new();
        let mut warm = Vec::new();
        for _ in 0..50 {
            let fresh = cron(&db, kind);
            let start = Instant::now();
            let result = fresh.trigger(&id).await.expect("cold trigger");
            cold.push(start.elapsed().as_nanos() as u64);
            assert_eq!(result, vec![json!({"n":42})]);
        }
        let reused = cron(&db, kind);
        assert_eq!(
            reused.trigger(&id).await.expect("warmup"),
            vec![json!({"n":42})]
        );
        for _ in 0..50 {
            let start = Instant::now();
            let result = reused.trigger(&id).await.expect("warm trigger");
            warm.push(start.elapsed().as_nanos() as u64);
            assert_eq!(result, vec![json!({"n":42})]);
        }
        output.push(
            json!({"kind":kind,"input":{"n":41},"output":[{"n":42}],"cold_ns":cold,"warm_ns":warm,"interpreter":interpreter}),
        );
    }
    println!("{}", json!({"cases":output}));
}
