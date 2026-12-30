//! Integration tests: the built plugin in a real broker, against each database.
//!
//! They need the compose stack in this folder, so plain `cargo test` skips them. Run them with
//! `tests/integration/run.sh`.

mod harness;

use harness::{Driver, PASSWORD, logs_in};

#[test]
#[ignore = "needs the compose stack"]
fn a_good_password_logs_in() {
    for d in Driver::ALL {
        assert!(logs_in(&d.broker(), "bridge", PASSWORD), "{d:?}");
    }
}
