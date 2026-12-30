//! MariaDB and MySQL, over a unix socket.

use std::path::Path;
use std::time::Duration;

use mysql::prelude::Queryable;
use mysql::{Conn, Opts, OptsBuilder, Row, from_row_opt};

use super::{CredentialRow, CredentialStore, StoreError};

const TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) struct MySqlStore {
    builder: OptsBuilder,
    conn: Option<Conn>,
    lookup_sql: String,
    secret_sql: String,
}

impl MySqlStore {
    /// Doesn't connect yet. The first lookup does.
    pub(crate) fn new(
        socket: &Path,
        db_name: &str,
        user: &str,
        password: Option<String>,
        credentials_table: &str,
        token_secrets_table: &str,
    ) -> Self {
        let builder = OptsBuilder::new()
            .socket(Some(socket.to_string_lossy()))
            .db_name(Some(db_name))
            .user(Some(user))
            .pass(password)
            .tcp_connect_timeout(Some(TIMEOUT))
            .read_timeout(Some(TIMEOUT))
            .write_timeout(Some(TIMEOUT));
        MySqlStore {
            builder,
            conn: None,
            // Safe to paste in: `Config` lets only letters, digits and underscores into a table name.
            lookup_sql: format!(
                "SELECT id, password, CAST(acl AS CHAR) AS acl, enabled \
                 FROM `{credentials_table}` WHERE username = ? LIMIT 1"
            ),
            secret_sql: format!("SELECT secret FROM `{token_secrets_table}` WHERE id = 1"),
        }
    }

    /// The open connection, or a new one.
    fn conn(&mut self) -> Result<&mut Conn, StoreError> {
        let conn = match self.conn.take() {
            Some(conn) => conn,
            None => {
                let opts = Opts::from(self.builder.clone());
                Conn::new(opts).map_err(|e| StoreError::Connect(e.to_string()))?
            }
        };
        Ok(self.conn.insert(conn))
    }
}

impl CredentialStore for MySqlStore {
    fn find_credential(&mut self, username: &str) -> Result<Option<CredentialRow>, StoreError> {
        let sql = self.lookup_sql.clone();
        let row = match self.conn()?.exec_first::<Row, _, _>(sql, (username,)) {
            Ok(row) => row,
            Err(e) => {
                self.conn = None; // reconnect on the next lookup
                return Err(StoreError::Query(e.to_string()));
            }
        };
        let Some(row) = row else {
            return Ok(None);
        };
        // A conversion error quotes the row, hash included, so it gets a fixed text.
        let (id, password_hash, acl_json, enabled) = from_row_opt::<(i64, String, Option<String>, bool)>(row)
            .map_err(|_| StoreError::BadRow("the row's columns have unexpected types".into()))?;
        Ok(Some(CredentialRow {
            id,
            password_hash,
            acl_json,
            enabled,
        }))
    }

    fn token_secret(&mut self) -> Result<Option<String>, StoreError> {
        let sql = self.secret_sql.clone();
        let row = match self.conn()?.query_first::<Row, _>(sql) {
            Ok(row) => row,
            Err(e) => {
                self.conn = None;
                return Err(StoreError::Query(e.to_string()));
            }
        };
        let Some(row) = row else {
            return Ok(None);
        };
        // A conversion error would quote the secret, so it gets a fixed text.
        let secret = from_row_opt::<String>(row)
            .map_err(|_| StoreError::BadRow("the secret column has an unexpected type".into()))?;
        Ok(Some(secret))
    }

    fn set_password(&mut self, password: Option<String>) {
        self.builder = self.builder.clone().pass(password);
        self.conn = None;
    }
}
