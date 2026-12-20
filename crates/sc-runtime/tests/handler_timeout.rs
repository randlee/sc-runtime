use sc_runtime::HANDLER_TIMEOUT;
use std::time::Duration;

#[test]
fn exports_the_daemon_handler_deadline() {
    assert_eq!(HANDLER_TIMEOUT, Duration::from_secs(30));
}
