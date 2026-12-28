//! Process exit status follows the error class in an operation envelope.

#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;

use hexide_testing::{child, declared_env, output_guarded};

#[test]
fn json_operation_failure_uses_sc_error_cli_exit_code() {
    let cwd = tempfile::tempdir().expect("temporary cwd");
    let socket = cwd.path().join("daemon.sock");
    let listener = UnixListener::bind(&socket).expect("bind");
    let endpoint = format!("uds:{}", socket.display());
    let envelope = serde_json::json!({
        "version": "1", "ok": false, "data": null,
        "error": {"version": "1", "code": "EXAMPLE.ARGUMENT", "class": "ARGUMENT", "message": "bad argument", "hints": [], "details": {}}
    });
    let body = envelope.to_string();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let count = stream.read(&mut buffer).expect("request");
            assert!(count > 0, "request ended early");
            request.extend_from_slice(&buffer[..count]);
            if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let headers = std::str::from_utf8(&request[..end]).expect("headers");
                let length: usize = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse().expect("content length"))
                    })
                    .expect("content length header");
                if request.len() >= end + 4 + length {
                    break;
                }
            }
        }
        write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body).expect("response");
    });
    let environment = declared_env(&["SYSTEMROOT"]);
    let mut command = child(env!("CARGO_BIN_EXE_{{project-name}}"), &environment);
    command.current_dir(cwd.path()).args([
        "--json",
        "--endpoint",
        &endpoint,
        "widget",
        "get",
        "--id",
        "item",
    ]);
    let output = output_guarded(command, &"operation failure");
    assert_eq!(
        output.status.code(),
        Some(i32::from(sc_error_cli::exit_code_for_class(
            "ARGUMENT",
            sc_error_cli::DEFAULT_EXIT
        )))
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout).expect("envelope"),
        envelope
    );
    server.join().expect("server");
}
