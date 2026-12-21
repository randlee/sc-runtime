//! CLI process. Report-only commands print a result. `daemon start` execs.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        Ok(cli::Command::DaemonStart { json }) => {
            let report = cli::exec_daemon(json);
            if !report.stderr.is_empty() {
                eprintln!("{}", report.stderr);
            }
            if !report.stdout.is_empty() {
                println!("{}", report.stdout);
            }
            report.code
        }
        Ok(cli::Command::Op(operation)) => cli::run(operation).await,
        Err(error) => {
            if let Some(help) = &error.help {
                print!("{help}");
            } else {
                eprintln!("{error}");
                if args.iter().any(|argument| argument == "--json")
                    && let Some(envelope) = error.input_envelope()
                    && let Ok(text) = serde_json::to_string(&envelope)
                {
                    println!("{text}");
                }
            }
            ExitCode::from(error.exit_code)
        }
    }
}
