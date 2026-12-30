//! Helpers for the integration tests: brokers, MQTT clients, rows, tokens and the secret row.
//!
//! Every name, password and secret here is a fake, throwaway test value.

use std::process::{Command, Stdio};

/// The password of every seeded row: the SHA-256 fixture's.
pub const PASSWORD: &str = "test";

/// The three databases. Every scenario runs once against each.
#[derive(Clone, Copy, Debug)]
pub enum Driver {
    MariaDb,
    MySql,
    PgSql,
}

impl Driver {
    pub const ALL: [Driver; 3] = [Driver::MariaDb, Driver::MySql, Driver::PgSql];

    fn name(self) -> &'static str {
        match self {
            Driver::MariaDb => "mariadb",
            Driver::MySql => "mysql",
            Driver::PgSql => "pgsql",
        }
    }

    /// The broker with `defer_unknown false`.
    pub fn broker(self) -> String {
        format!("broker-{}", self.name())
    }
}

/// True if `user` can log in. QoS 0 publishes are never acked, so this says nothing about ACLs.
pub fn logs_in(host: &str, user: &str, password: &str) -> bool {
    publish(host, user, password, "login/check", "1")
}

/// Publish one message. True if the login worked, even if an ACL dropped the message.
pub fn publish(host: &str, user: &str, password: &str, topic: &str, message: &str) -> bool {
    mosquitto_pub(host, user, password, &["-t", topic, "-m", message])
}

fn mosquitto_pub(host: &str, user: &str, password: &str, args: &[&str]) -> bool {
    Command::new("mosquitto_pub")
        .args(["-h", host, "-u", user, "-P", password])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
