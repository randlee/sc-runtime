//! Run test children through the product supervisor on an independent runtime.
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::process::{Command, Output};
use std::time::Duration;

use super::supervisor::{ChildEnv, ChildSpec, supervise};

// Failure-only guard, above cold builds; readiness and correctness use causal signals.
pub(super) const FAILURE_GUARD: Duration = sc_cron::ManualClock::HANG_GUARD;

/// Run an owned child; the timer is a failure-only hang guard.
pub(super) fn output(command: &mut Command, guard: Duration) -> Output {
    output_with_input(command, guard, b"")
}

fn output_with_input(command: &Command, guard: Duration, input: &[u8]) -> Output {
    let program = command.get_program().to_os_string();
    let args: Vec<_> = command.get_args().map(OsString::from).collect();
    let exact_test = args.iter().any(|arg| arg == "--exact");
    let cwd = command.get_current_dir().map_or_else(
        || std::env::current_dir().expect("test current directory"),
        std::path::Path::to_path_buf,
    );
    // Only platform/tool locations used by these real subprocess tests are
    // inherited; test-specific inputs are supplied on the Command below.
    let mut env: BTreeMap<OsString, (OsString, OsString)> = [
        "PATH",
        "HOME",
        "SYSTEMROOT",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
    ]
    .into_iter()
    .filter_map(|name| std::env::var_os(name).map(|value| (OsString::from(name), value)))
    .map(|(key, value)| (env_key(&key), (key, value)))
    .collect();
    for (key, value) in command.get_envs() {
        if let Some(value) = value {
            env.insert(env_key(key), (key.to_os_string(), value.to_os_string()));
        } else {
            env.remove(&env_key(key));
        }
    }
    let input = input.to_vec();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("supervisor runtime");
        let (expired, expiry) = tokio::sync::oneshot::channel();
        let (cancel, cancelled) = std::sync::mpsc::channel::<()>();
        let timer = std::thread::spawn(move || {
            if matches!(
                cancelled.recv_timeout(guard),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = expired.send(());
            }
        });
        let spec = ChildSpec {
            program: std::path::Path::new(&program),
            args,
            cwd: &cwd,
            input: &input,
            env: ChildEnv::Only {
                keep: Vec::new(),
                set: env.into_values().collect(),
            },
        };
        let captured = runtime.block_on(supervise(&spec, 32 * 1024 * 1024, async {
            let _ = expiry.await;
        }));
        let _ = cancel.send(());
        timer.join().expect("supervisor guard thread");
        let captured = captured.expect("test child supervisor failed");
        let status = captured.status.unwrap_or_else(|| {
            panic!(
                "test child guard expired; stdout: {}; stderr: {}",
                String::from_utf8_lossy(&captured.stdout.bytes),
                String::from_utf8_lossy(&captured.stderr.bytes),
            )
        });
        assert!(
            !captured.stdout.truncated && !captured.stderr.truncated,
            "test child output exceeded capture limit"
        );
        if exact_test {
            let stdout = String::from_utf8_lossy(&captured.stdout.bytes);
            assert!(
                stdout.lines().any(|line| line == "running 1 test"),
                "exact child selection did not run one test; stdout: {stdout}; stderr: {}",
                String::from_utf8_lossy(&captured.stderr.bytes)
            );
        }
        Output {
            status,
            stdout: captured.stdout.bytes,
            stderr: captured.stderr.bytes,
        }
    })
    .join()
    .expect("test child supervisor thread")
}

fn env_key(key: &OsStr) -> OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let units: Vec<_> = key
            .encode_wide()
            .map(|unit| {
                if (u16::from(b'a')..=u16::from(b'z')).contains(&unit) {
                    unit - 32
                } else {
                    unit
                }
            })
            .collect();
        OsString::from_wide(&units)
    }
    #[cfg(not(windows))]
    {
        key.to_os_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn exact_child_selection_rejects_zero_matching_tests() {
        let failure = std::panic::catch_unwind(|| {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args(["--exact", "no_such_test_in_this_binary"]);
            output(&mut command, FAILURE_GUARD)
        });
        assert!(failure.is_err(), "a zero-test child must not pass");
    }

    #[test]
    fn supervisor_preserves_input_and_environment_override() {
        const FLAG: &str = "SC_CRON_SUPERVISOR_HELPER_CHILD";
        if std::env::var(FLAG).as_deref() == Ok("1") {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).unwrap();
            println!(
                "input={input}; env={}",
                std::env::var("SC_CRON_SUPERVISOR_VALUE").unwrap()
            );
            return;
        }
        let module = module_path!().split_once("::").unwrap().1;
        let name = format!("{module}::supervisor_preserves_input_and_environment_override");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", &name, "--nocapture"])
            .env(FLAG, "1")
            .env("SC_CRON_SUPERVISOR_VALUE", "selected");
        let result = output_with_input(&command, FAILURE_GUARD, b"payload");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("input=payload; env=selected"));
    }
}
