//! Where password credentials and the token secret come from. Auth code sees only `CredentialStore`, never SQL.

use thiserror::Error;

#[cfg(test)]
pub(crate) mod fake;
#[cfg(feature = "mysql")]
pub(crate) mod mysql;
#[cfg(feature = "postgres")]
pub(crate) mod postgres;

/// One `mosquitto_credentials` row: only the granted columns. `Debug` hides the hash.
#[derive(Clone, PartialEq)]
pub(crate) struct CredentialRow {
    pub id: i64,
    pub password_hash: String,
    pub acl_json: Option<String>,
    pub enabled: bool,
}

impl std::fmt::Debug for CredentialRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialRow")
            .field("id", &self.id)
            .field("password_hash", &format_args!("<redacted>"))
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

// Only the real stores build these. A build with neither driver has none.
#[cfg_attr(not(any(feature = "mysql", feature = "postgres")), allow(dead_code))]
#[derive(Debug, Error)]
pub(crate) enum StoreError {
    #[error("database connection failed: {0}")]
    Connect(String),
    #[error("database query failed: {0}")]
    Query(String),
    /// The database answered, but a column couldn't be read. Only this row is bad, so other lookups can still work.
    #[error("unreadable database row: {0}")]
    BadRow(String),
}

pub(crate) trait CredentialStore {
    /// The row for `username`, `None` if there isn't one. An `Err` always denies.
    fn find_credential(&mut self, username: &str) -> Result<Option<CredentialRow>, StoreError>;

    /// The `mosquitto_token_secrets` row's `secret`, `None` if there's no row. An `Err` keeps the secret in memory.
    fn token_secret(&mut self) -> Result<Option<String>, StoreError>;

    /// A new database password (after SIGHUP). Stores without one ignore it.
    fn set_password(&mut self, _password: Option<String>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_hash() {
        let row = CredentialRow {
            id: 7,
            password_hash: "0".repeat(64),
            acl_json: None,
            enabled: true,
        };
        let shown = format!("{row:?}");
        assert_eq!(
            shown,
            r#"CredentialRow { id: 7, password_hash: <redacted>, enabled: true, .. }"#
        );
    }
}
