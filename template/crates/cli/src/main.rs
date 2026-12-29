//! CLI process. Report-only commands print a result. `daemon start` execs.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match {{project-name | replace: "-", "_"}}_cli::parse(&args) {
        Ok({{project-name | replace: "-", "_"}}_cli::Command::DaemonStart { json }) => {
            let report = {{project-name | replace: "-", "_"}}_cli::exec_daemon(json);
            if !report.stderr.is_empty() {
                eprintln!("{}", report.stderr);
            }
            if !report.stdout.is_empty() {
                println!("{}", report.stdout);
            }
            report.code
        }
        Ok({{project-name | replace: "-", "_"}}_cli::Command::Op(operation)) => {{project-name | replace: "-", "_"}}_cli::run(operation).await,
        Ok({{project-name | replace: "-", "_"}}_cli::Command::Help { text, exit_code }) => {
            print!("{text}");
            ExitCode::from(exit_code)
        }
        Err(error) => ExitCode::from(sc_error_cli::report(
            &error,
            args.iter().any(|argument| argument == "--json"),
            sc_error_cli::DEFAULT_EXIT,
        )),
    }
}
