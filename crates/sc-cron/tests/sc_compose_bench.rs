//! Compare one sc-compose render across shell, Python and the Monty host bridge.
#![cfg(unix)]
#![expect(clippy::expect_used, reason = "benchmark harness")]
mod common;

use common::{Fixture, WAIT, child_env, idle_job};
use sc_cron::{HookTarget, MontyHostRegistry, RunOutcome, ScComposeHostConfig, ScheduleSpec};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WARMUPS: usize = 3;
const RUNS: usize = 50;
const MONTY_HOOK: &str = r#"
def cron_stop(hook):
    return {"action": "continue", "reason": "ok"}
def cron_tick(hook):
    result = sc_compose_run("render", hook["payload"]["compose_args"])
    if result["stdout"] != "Hello bench\n":
        raise RuntimeError("unexpected render")
    return None
"#;
const PYTHON_HOOK: &str = r#"import subprocess, sys
result = subprocess.run(sys.argv[1:], check=True, capture_output=True, text=True)
sys.stdout.write(result.stdout)
"#;

fn measure(mut run: impl FnMut()) -> Duration {
    for _ in 0..WARMUPS {
        run();
    }
    let mut elapsed = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        run();
        elapsed.push(start.elapsed());
    }
    elapsed.sort_unstable();
    (elapsed[RUNS / 2 - 1] + elapsed[RUNS / 2]) / 2
}

fn checked(mut command: std::process::Command) {
    let output = command.output().expect("launch benchmark command");
    assert!(
        output.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).expect("UTF-8 output"),
        "Hello bench\n"
    );
}

#[test]
#[ignore = "benchmark: requires sc-compose, python3.11 and python3.14"]
fn bench_sc_compose_hook_paths() {
    assert_eq!(
        std::env::var("SC_CRON_BENCH").as_deref(),
        Ok("1"),
        "set SC_CRON_BENCH=1"
    );
    let temp = tempfile::tempdir().expect("benchmark directory");
    let root = temp.path().to_str().expect("UTF-8 benchmark directory");
    let vars = temp.path().join("vars.json");
    let script = temp.path().join("hook.py");
    std::fs::write(temp.path().join("template.j2"), "Hello {{ name }}").expect("template");
    std::fs::write(&vars, r#"{"name":"bench"}"#).expect("variables");
    std::fs::write(&script, PYTHON_HOOK).expect("Python hook");
    let vars = vars.to_str().expect("UTF-8 variable file");
    let argv = [
        "render",
        "--root",
        root,
        "--mode",
        "file",
        "--file",
        "template.j2",
        "--var-file",
        vars,
    ];
    let bash = measure(|| {
        let mut command = child_env::command("bash");
        command.current_dir(temp.path());
        command
            .args(["-c", "exec \"$@\"", "--", "sc-compose"])
            .args(argv);
        checked(command);
    });
    let python = |interpreter| {
        measure(|| {
            let mut command = child_env::command(interpreter);
            command.current_dir(temp.path());
            command.arg(&script).arg("sc-compose").args(argv);
            checked(command);
        })
    };
    let python311 = python("python3.11");
    let python314 = python("python3.14");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut fixture = Fixture::new();
    fixture.scheduler = fixture.scheduler.with_monty_hosts(
        MontyHostRegistry::new()
            .with_sc_compose(
                ScComposeHostConfig::default()
                    .with_working_directory(temp.path())
                    .expect("benchmark working directory"),
            )
            .expect("host registry"),
    );
    let spec = ScheduleSpec::with_hook(
        "bench",
        "* * * * *",
        sc_cron::ManualClock::HANG_GUARD,
        json!({"compose_args": &argv[1..]}),
        HookTarget::monty(MONTY_HOOK).expect("hook"),
    )
    .expect("schedule");
    fixture.start(spec);
    let monty = measure(|| {
        fixture.clock.advance(chrono::Duration::seconds(60));
        let runs = runtime.block_on(async {
            tokio::time::timeout(WAIT, fixture.scheduler.run_due(idle_job()))
                .await
                .expect("hang guard")
                .expect("run due")
        });
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].outcome, RunOutcome::Ok);
    });
    let cases = [
        ("bash", bash),
        ("python3.11", python311),
        ("python3.14", python314),
        ("monty", monty),
    ];
    let rows = cases
        .iter()
        .map(|(name, time)| {
            let ms = time.as_secs_f64() * 1000.0;
            println!("{name}: {ms:.3} ms median ({RUNS} runs)");
            format!("<tr><th>{name}</th><td>{ms:.3}</td></tr>\n")
        })
        .collect::<String>();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../site/reports/benchmark")
        .join(format!("v{}", env!("CARGO_PKG_VERSION")))
        .join("index.html");
    std::fs::create_dir_all(path.parent().expect("report directory"))
        .expect("create report directory");
    std::fs::write(&path, format!("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Hook benchmark</title></head><body><h1>sc-compose render benchmark</h1><p>{WARMUPS} warm-ups; {RUNS} timed calls per case.</p><table><thead><tr><th>Case</th><th>Median ms</th></tr></thead><tbody>\n{rows}</tbody></table></body></html>\n")).expect("write report");
    println!("Report: {}", path.display());
}
