//! Helpers for the integration tests: brokers, MQTT clients, rows, tokens and the secret row.
//!
//! Every name, password and secret here is a fake, throwaway test value.

use std::fs;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use mysql::prelude::Queryable;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The password of every seeded row: the SHA-256 fixture's.
pub const PASSWORD: &str = "test";

/// The secret every database's seed puts in `mosquitto_token_secrets`.
pub const FIRST_SECRET: &str = "fake-integration-secret-1";

/// The secret the last `write_secret` put in every database. `None` means `FIRST_SECRET`.
static CURRENT_SECRET: Mutex<Option<String>> = Mutex::new(None);
const ROOT_PASSWORD: &str = "fake-root-password";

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

    /// The broker with `defer_unknown true` and a `password_file`.
    pub fn defer_broker(self) -> String {
        format!("broker-{}-defer", self.name())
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

/// Publish a retained message. An empty `message` clears the topic's retained message.
pub fn publish_retained(host: &str, user: &str, password: &str, topic: &str, message: &str) {
    let ok = if message.is_empty() {
        mosquitto_pub(host, user, password, &["-t", topic, "-r", "-n"])
    } else {
        mosquitto_pub(host, user, password, &["-t", topic, "-r", "-m", message])
    };
    assert!(ok, "{user} couldn't log in to {host} to publish");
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

/// A `mosquitto_sub` running in the background.
pub struct Sub {
    child: Child,
}

/// What a finished subscriber printed.
#[derive(Debug)]
pub struct SubResult {
    /// Each message as "topic payload".
    pub lines: Vec<String>,
    /// True if the broker refused a (re)connect.
    pub refused: bool,
    /// True if the broker denied the subscription itself.
    pub subscribe_denied: bool,
    /// True if it was still connected when `-W` ran out.
    pub timed_out: bool,
}

impl Sub {
    /// Subscribe to `filter` for `seconds`, then exit. If the broker drops it, it reconnects.
    pub fn start(host: &str, user: &str, password: &str, filter: &str, seconds: u32) -> Sub {
        Sub::start_with(host, user, password, filter, seconds, &[])
    }

    /// Like `start`, with extra `mosquitto_sub` arguments, such as `-i` or `-k`.
    pub fn start_with(host: &str, user: &str, password: &str, filter: &str, seconds: u32, extra: &[&str]) -> Sub {
        let child = Command::new("mosquitto_sub")
            .args(["-h", host, "-u", user, "-P", password, "-t", filter, "-v"])
            .args(["-W", &seconds.to_string()])
            .args(extra)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start mosquitto_sub");
        // Give it time to connect and subscribe before anything is published.
        sleep(Duration::from_secs(1));
        Sub { child }
    }

    /// The process id, to send it signals.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Wait for it to exit, and collect what it printed.
    pub fn finish(mut self) -> SubResult {
        // A safety net: a client that keeps reconnecting can run long past its -W.
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.child.try_wait().expect("check mosquitto_sub").is_none() {
            if Instant::now() > deadline {
                self.child.kill().expect("stop mosquitto_sub");
                break;
            }
            sleep(Duration::from_millis(100));
        }
        let out = self.child.wait_with_output().expect("wait for mosquitto_sub");
        // Messages go to stdout. Errors, and "Timed out", go to stderr.
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        SubResult {
            lines: stdout.lines().map(str::to_owned).collect(),
            refused: stderr.contains("not authorised"),
            subscribe_denied: stderr.contains("All subscription requests were denied"),
            // mosquitto_sub exits with 27 when -W runs out.
            timed_out: out.status.code() == Some(27),
        }
    }
}

/// Run one SQL statement as the database's root user.
pub fn sql(d: Driver, statement: &str) {
    match d {
        Driver::MariaDb | Driver::MySql => {
            let socket = match d {
                Driver::MariaDb => "/sockets/mariadb/mysqld.sock",
                _ => "/sockets/mysql/mysqld.sock",
            };
            let opts = mysql::OptsBuilder::new()
                .socket(Some(socket))
                .user(Some("root"))
                .pass(Some(ROOT_PASSWORD))
                .db_name(Some("app_db"));
            let mut conn = mysql::Conn::new(opts).expect("connect as root");
            conn.query_drop(statement).expect(statement);
        }
        Driver::PgSql => {
            let mut client = postgres::Config::new()
                .host("postgres")
                .user("postgres")
                .password(ROOT_PASSWORD)
                .dbname("app_db")
                .connect(postgres::NoTls)
                .expect("connect as root");
            client.batch_execute(statement).expect(statement);
        }
    }
}

/// Change the `bridge` row, for example `edit_bridge(d, "enabled = FALSE")`.
pub fn edit_bridge(d: Driver, change: &str) {
    sql(
        d,
        &format!("UPDATE mosquitto_credentials SET {change} WHERE username = 'bridge'"),
    );
}

/// Rename the credentials table, so every query the plugin makes fails.
pub fn hide_table(d: Driver) {
    sql(d, "ALTER TABLE mosquitto_credentials RENAME TO hidden_credentials");
}

/// Undo `hide_table`.
pub fn unhide_table(d: Driver) {
    sql(d, "ALTER TABLE hidden_credentials RENAME TO mosquitto_credentials");
}

/// A token for `user`, signed with the current secret, expiring `expires_in` seconds from now.
pub fn token(user: &str, expires_in: i64, acl: Value) -> String {
    let secret = current_secret();
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some(kid_of(&secret));
    let now = now();
    let claims = json!({
        "iss": "example.com",
        "aud": "mqtt",
        "sub": user,
        "iat": now,
        "exp": now + expires_in,
        "acl": acl,
    });
    let key = EncodingKey::from_secret(secret.as_bytes());
    encode(&header, &claims, &key).expect("sign")
}

fn now() -> i64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock");
    since_epoch.as_secs() as i64
}

/// The first 16 hex characters of sha256(secret), the same rule as the plugin and the web app.
fn kid_of(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..16].to_string()
}

fn current_secret() -> String {
    let current = CURRENT_SECRET.lock().expect("secret lock");
    current.clone().unwrap_or_else(|| FIRST_SECRET.to_string())
}

/// Replace the secret in every database, as the web app does when it rotates it: row 1 gets a new value.
pub fn write_secret(value: &str) {
    for d in Driver::ALL {
        sql(d, "DELETE FROM mosquitto_token_secrets");
        sql(
            d,
            &format!("INSERT INTO mosquitto_token_secrets (id, secret) VALUES (1, '{value}')"),
        );
    }
    *CURRENT_SECRET.lock().expect("secret lock") = Some(value.to_string());
}

/// Delete the secret row in every database.
pub fn delete_secret() {
    for d in Driver::ALL {
        sql(d, "DELETE FROM mosquitto_token_secrets");
    }
}

/// Rename the secret table, so reading the secret fails with a database error.
pub fn hide_secret_table(d: Driver) {
    sql(d, "ALTER TABLE mosquitto_token_secrets RENAME TO hidden_token_secrets");
}

/// Undo `hide_secret_table`.
pub fn unhide_secret_table(d: Driver) {
    sql(d, "ALTER TABLE hidden_token_secrets RENAME TO mosquitto_token_secrets");
}

/// Wait long enough for a tick to run (the brokers use `revalidate_interval 1`).
pub fn wait_tick() {
    sleep(Duration::from_millis(2500));
}

/// How many lines of `host`'s log contain `needle`.
pub fn log_count(host: &str, needle: &str) -> usize {
    let log = fs::read_to_string(format!("/logs/{host}.log")).expect("read the broker log");
    log.lines().filter(|line| line.contains(needle)).count()
}

/// Runs its closure when dropped, so a test puts things back even if an assert fails.
pub struct Restore<F: FnMut()>(pub F);

impl<F: FnMut()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}
