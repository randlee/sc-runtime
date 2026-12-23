//! Declared tool and platform inputs for test-owned child processes.
use std::ffi::OsStr;
use std::process::Command;

pub(crate) fn command(program: impl AsRef<OsStr>) -> Command {
    let environment = hexide_testing::declared_env(&[
        "PATH",
        "HOME",
        "USERPROFILE",
        "SYSTEMROOT",
        "SystemRoot",
        "WINDIR",
        "TMP",
        "TEMP",
        "TMPDIR",
        "LANG",
        "LC_ALL",
        "PYTHONPATH",
        "VIRTUAL_ENV",
        "USER",
        "USERNAME",
    ]);
    hexide_testing::child(
        program.as_ref().to_str().expect("child executable"),
        &environment,
    )
}
