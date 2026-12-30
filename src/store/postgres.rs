//! PostgreSQL, over a unix socket with peer auth.

use std::path::Path;
use std::time::Duration;

use postgres::{Client, Config, NoTls, Row};

use super::{CredentialRow, CredentialStore, StoreError};

pub(crate) struct PgStore {
    config: Config,
    client: Option<Client>,
    lookup_sql: String,
    secret_sql: String,
}

impl PgStore {
    /// `socket_dir` is the folder holding the socket, such as /var/run/postgresql. Doesn't connect yet.
    pub(crate) fn new(
        socket_dir: &Path,
        db_name: &str,
        user: &str,
        credentials_table: &str,
        token_secrets_table: &str,
    ) -> Self {
        let mut config = Config::new();
        config
            .host_path(socket_dir)
            .dbname(db_name)
            .user(user)
            .connect_timeout(Duration::from_secs(2))
            .options("-c statement_timeout=2000");
        PgStore {
            config,
            client: None,
            // Safe to paste in: `Config` lets only letters, digits and underscores into a table name.
            lookup_sql: format!(
                "SELECT id, password, acl::text AS acl, enabled \
                 FROM \"{credentials_table}\" WHERE username = $1 LIMIT 1"
            ),
            secret_sql: format!("SELECT secret FROM \"{token_secrets_table}\" WHERE id = 1"),
        }
    }

    /// The open connection, or a new one.
    fn client(&mut self) -> Result<&mut Client, StoreError> {
        let client = match self.client.take() {
            Some(client) => client,
            None => self
                .config
                .connect(NoTls)
                .map_err(|e| StoreError::Connect(describe(&e)))?,
        };
        Ok(self.client.insert(client))
    }
}

/// The error's text. `Display` alone says only "db error" or "error deserializing column 0", so add the detail.
fn describe(e: &postgres::Error) -> String {
    match e.as_db_error() {
        Some(db) => format!("{}: {}", db.severity(), db.message()),
        None => match std::error::Error::source(e) {
            Some(cause) => format!("{e}: {cause}"),
            None => e.to_string(),
        },
    }
}

/// Read the columns. A wrong type is an `Err`, never a panic.
fn to_credential(row: &Row) -> Result<CredentialRow, postgres::Error> {
    Ok(CredentialRow {
        id: row.try_get("id")?,
        password_hash: row.try_get("password")?,
        acl_json: row.try_get("acl")?,
        enabled: row.try_get("enabled")?,
    })
}

impl CredentialStore for PgStore {
    fn find_credential(&mut self, username: &str) -> Result<Option<CredentialRow>, StoreError> {
        let sql = self.lookup_sql.clone();
        let row = match self.client()?.query_opt(sql.as_str(), &[&username]) {
            Ok(row) => row,
            Err(e) => {
                self.client = None; // reconnect on the next lookup
                return Err(StoreError::Query(describe(&e)));
            }
        };
        let Some(row) = row else {
            return Ok(None);
        };
        to_credential(&row)
            .map(Some)
            .map_err(|e| StoreError::BadRow(describe(&e)))
    }

    fn token_secret(&mut self) -> Result<Option<String>, StoreError> {
        let sql = self.secret_sql.clone();
        let row = match self.client()?.query_opt(sql.as_str(), &[]) {
            Ok(row) => row,
            Err(e) => {
                self.client = None;
                return Err(StoreError::Query(describe(&e)));
            }
        };
        let Some(row) = row else {
            return Ok(None);
        };
        // A type error names the column, never its value; a NULL secret becomes `Ok(None)` (fail closed).
        row.try_get::<_, Option<String>>("secret")
            .map_err(|e| StoreError::BadRow(describe(&e)))
    }
}
