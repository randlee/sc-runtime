use sc_cron::{Cron, CronApp, LogLevel, NewSchedule, Schedule};
use sc_error::Error as StorageError;
use sc_error::Error as InvokeError;
use sc_invoke::{Env, Invoker, Invokers, Job, JobKind, Output, ProcessInvoker, PythonInvoker};
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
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
        "python3.11" | "python3.15" => Box::new(PythonInvoker),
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
    let python311 =
        std::env::var("SC_BENCH_PYTHON_3_11").expect("SC_BENCH_PYTHON_3_11 is required");
    let python315 =
        std::env::var("SC_BENCH_PYTHON_3_15").expect("SC_BENCH_PYTHON_3_15 is required");
    let cases = [
        ("monty", json!({"source":"[{'n': input['n'] + 1}]"})),
        (
            "python3.11",
            json!({"script":root.join("hook.py"), "interpreter":python311, "args":[]}),
        ),
        (
            "python3.15",
            json!({"script":root.join("hook.py"), "interpreter":python315, "args":[]}),
        ),
        (
            "process",
            json!({"argv":["/bin/bash",root.join("hook.sh")]}),
        ),
    ];
    let db =
        SharedDb::open_in_memory_with_observability(Arc::new(Observer)).expect("open database");
    db.apply_schema("CREATE TABLE sc_cron_schedules(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, body TEXT NOT NULL)").expect("create schedule table");
    let mut output = Vec::new();
    for (kind, spec) in cases {
        let initial = cron(&db, kind);
        let id = initial
            .add(NewSchedule {
                name: kind.into(),
                cron: "@hourly".into(),
                job: Job {
                    kind: JobKind::new(if kind.starts_with("python") {
                        "python"
                    } else {
                        kind
                    })
                    .unwrap(),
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
            json!({"kind":kind,"input":{"n":41},"output":[{"n":42}],"cold_ns":cold,"warm_ns":warm}),
        );
    }
    println!("{}", json!({"cases":output}));
}
