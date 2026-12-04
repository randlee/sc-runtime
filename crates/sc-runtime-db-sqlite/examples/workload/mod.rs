//! Shared inputs and timed control flow; included unchanged by both probes.
use chrono::Utc;
use std::{
    future::Future,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use tokio::task::JoinSet;
pub type Error = Box<dyn std::error::Error + Send + Sync>;
#[derive(Clone, Debug)]
pub struct Record {
    pub key: String,
    pub team: String,
    pub agent: String,
    pub envelope: String,
}
pub trait Store: Clone + Send + Sync + 'static {
    fn open(path: &Path) -> Result<Self, Error>;
    fn write(&self, row: &Record) -> impl Future<Output = Result<(), Error>> + Send;
    fn transaction(&self, rows: Vec<Record>) -> impl Future<Output = Result<(), Error>> + Send;
    fn source() -> (&'static str, &'static str);
    fn rows(path: &Path) -> Result<u64, Error>;
}
fn record(i: usize, run: &str) -> Record {
    let team = "capacity-direct-team".to_owned();
    let envelope = serde_json::json!({
        "from": "capacity-direct-agent", "text": format!("capacity-direct-{run}-{i}"),
        "timestamp": Utc::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
        "read": false, "source_team": team, "requires_ack": false
    })
    .to_string();
    Record {
        key: format!("atm:capacity-direct-{run}-{i}"),
        team,
        agent: "capacity-direct-recipient".to_owned(),
        envelope,
    }
}
async fn measure<S: Store>(db: S, case: &str, run: String) -> serde_json::Value {
    let mut admitted = 0;
    let mut errors = 0;
    let mut rates = Vec::new();
    let started = Instant::now();
    let width = if case == "transaction" { 2 } else { 1 };
    while rates.len() < 10 || started.elapsed() < Duration::from_secs(20) {
        let next = Arc::new(AtomicUsize::new(0));
        let start = Instant::now();
        let before = admitted;
        let offset = rates.len() * 1000;
        let mut tasks = JoinSet::new();
        for _ in 0..512 {
            let db = db.clone();
            let next = next.clone();
            let run = run.clone();
            tasks.spawn(async move {
                let mut accepted = 0;
                loop {
                    let i = next.fetch_add(width, Relaxed);
                    if i >= 1000 {
                        break;
                    }
                    let result = if width == 1 {
                        db.write(&record(offset + i, &run)).await
                    } else {
                        let rows = vec![record(offset + i, &run), record(offset + i + 1, &run)];
                        db.transaction(rows).await
                    };
                    if let Err(error) = result {
                        eprintln!("{error}");
                        return (accepted, 1);
                    }
                    accepted += width;
                }
                (accepted, 0)
            });
        }
        let mut accepted = 0;
        while let Some(result) = tasks.join_next().await {
            match result {
                Ok((count, failures)) => {
                    accepted += count;
                    errors += failures;
                }
                Err(error) => {
                    eprintln!("{error}");
                    errors += 1;
                }
            }
        }
        admitted += accepted;
        rates.push((admitted - before) as f64 / start.elapsed().as_secs_f64());
        if errors != 0 {
            break;
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let transactions = (case == "transaction").then_some(admitted / 2);
    serde_json::json!({"admitted": admitted, "errors": errors, "completed": admitted, "seconds": seconds, "interval_rates": rates, "transactions": transactions})
}
pub async fn entry<S: Store>() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 || !["write", "transaction"].contains(&args[1].as_str()) {
        return Err("expected case and paired run id".into());
    }
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("probe.sqlite");
    let db = S::open(&path)?;
    let mut sample = measure(db, &args[1], args[2].clone()).await;
    sample["rows_found"] = S::rows(&path)?.into();
    let connection = rusqlite::Connection::open(&path)?;
    sample["observed_journal_mode"] = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0))?
        .into();
    sample["interval_count"] = sample["interval_rates"]
        .as_array()
        .ok_or("missing rates")?
        .len()
        .into();
    sample["rate_unit"] = "row_writes/s".into();
    sample["transaction_rates"] = if args[1] == "transaction" {
        sample["interval_rates"]
            .as_array()
            .ok_or("missing rates")?
            .iter()
            .map(|x| x.as_f64().map(|x| x / 2.0))
            .collect::<Option<Vec<_>>>()
            .ok_or("invalid rate")?
            .into()
    } else {
        serde_json::Value::Null
    };
    let (file, text) = S::source();
    let settings: Vec<_> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            [
                "busy_timeout(",
                "foreign_keys",
                "cache_size",
                "WRITER_CACHE_KIB",
                "synchronous",
            ]
            .iter()
            .any(|needle| line.contains(needle))
        })
        .map(|(line, code)| format!("{file}:{} {code}", line + 1))
        .collect();
    sample["source_cited_per_connection_settings"] = settings.into();
    sample["synchronous"] =
        "not explicitly set by cited source; not observed on writer connection".into();
    println!("{sample}");
    Ok(())
}
