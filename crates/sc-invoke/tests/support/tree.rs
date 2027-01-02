use crate::{Job, JobKind};
use serde_json::{Value, json};
use std::time::Duration;

type Task = tokio::task::JoinHandle<Result<Vec<Value>, sc_error::Error>>;

// The child points its stdout and stderr at FIFOs the test reads, then forks;
// the grandchild inherits both. Each stream reaches EOF only once every holder
// has exited. Both processes then block reading a FIFO the test holds open.
pub struct Tree {
    pub task: Task,
    pub child: u32,
    pub streams: [std::thread::JoinHandle<()>; 2],
    _hold: std::fs::File,
    _dir: tempfile::TempDir,
}
pub async fn start(timeout: Duration, run: impl FnOnce(Job) -> Task) -> Tree {
    use std::io::{BufRead, Read};
    let dir = tempfile::tempdir().unwrap();
    let fifo = |name: &str| {
        let path = dir.path().join(name);
        let environment = hexide_testing::declared_env(&["PATH"]);
        let mut command = hexide_testing::child("mkfifo", &environment);
        command.arg(&path);
        assert!(
            hexide_testing::output_guarded(command, &"create FIFO")
                .status
                .success()
        );
        path
    };
    let (out, err, hold) = (fifo("out"), fifo("err"), fifo("hold"));
    // Read-write open never blocks, so the test is a writer before the child reads.
    let hold_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&hold)
        .unwrap();
    // Only the grandchild signals readiness. At this point both writers
    // are inherited, and neither process can finish until the test lets go.
    let script = r#"
import os, sys
for fd, path in [(1, sys.argv[1]), (2, sys.argv[2])]:
    stream = os.open(path, os.O_WRONLY)
    os.dup2(stream, fd)
    os.close(stream)
hold = os.open(sys.argv[3], os.O_RDONLY)
if os.fork() == 0:
    print(os.getppid(), os.getpid(), flush=True)
os.read(hold, 1)
"#;
    let task = run(Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": ["python3", "-c", script, out, err, hold]}),
        timeout,
    });
    // Opening a FIFO for reading blocks until the child opens it for writing.
    let (ids, ready) = tokio::sync::oneshot::channel();
    let stdout = std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(std::fs::File::open(out).unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        ids.send(line).unwrap();
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
    });
    let stderr = std::thread::spawn(move || {
        let mut rest = Vec::new();
        std::fs::File::open(err)
            .unwrap()
            .read_to_end(&mut rest)
            .unwrap();
    });
    let line = ready.await.unwrap();
    let pids: Vec<u32> = line
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect();
    assert!(pids.len() == 2 && pids[0] > 0 && pids[1] > 0 && pids[0] != pids[1]);
    assert!(exists(pids[0]));
    Tree {
        task,
        child: pids[0],
        streams: [stdout, stderr],
        _hold: hold_file,
        _dir: dir,
    }
}
pub fn exists(pid: u32) -> bool {
    let environment = hexide_testing::declared_env(&["PATH"]);
    let mut command = hexide_testing::child("kill", &environment);
    command.args(["-0", &pid.to_string()]);
    hexide_testing::output_guarded(command, &"process existence")
        .status
        .success()
}
// Both inherited streams reach EOF: the grandchild and the child have exited.
pub async fn streams_closed(streams: [std::thread::JoinHandle<()>; 2]) {
    tokio::task::spawn_blocking(move || {
        for stream in streams {
            stream.join().unwrap();
        }
    })
    .await
    .unwrap();
}
