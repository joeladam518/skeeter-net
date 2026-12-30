//! `plugin_opt_*` lines → a validated `Config`.

use std::collections::HashMap;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DbDriver {
    MariaDb,
    MySql,
    PgSql,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Config {
    pub db_driver: DbDriver,
    pub db_socket: PathBuf,
    pub db_name: String,
    pub db_user: String,
    pub db_password_file: Option<PathBuf>,
    pub db_credentials_table: String,
    pub db_token_secrets_table: String,
    pub token_username_prefix: String,
    pub token_issuer: String,
    pub token_audience: String,
    pub revalidate_interval: u64,
    /// Pass an unknown username to the broker's next auth method instead of refusing it. Only for migrating from
    /// `password_file`, so it's off unless the config says `true`.
    pub defer_unknown: bool,
}

impl Config {
    pub(crate) fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<Config, ConfigError> {
        let mut opts: HashMap<&str, &str> = HashMap::new();
        for (key, value) in pairs {
            if !KNOWN.contains(&key) {
                return Err(ConfigError::Unknown(key.to_string()));
            }
            if opts.insert(key, value.trim()).is_some() {
                return Err(ConfigError::Duplicate(key.to_string()));
            }
        }
        let opts = Opts(opts);
        let db_driver = match opts.required("db_driver")? {
            "mariadb" => DbDriver::MariaDb,
            "mysql" => DbDriver::MySql,
            "pgsql" => DbDriver::PgSql,
            other => {
                return Err(invalid("db_driver", other, "must be mariadb, mysql or pgsql"));
            }
        };
        let token_username_prefix = opts.optional("token_username_prefix").unwrap_or("web-");
        let revalidate_interval = match opts.optional("revalidate_interval") {
            None => 60,
            Some(raw) => match raw.parse::<u64>() {
                Ok(n) if n > 0 => n,
                _ => {
                    return Err(invalid(
                        "revalidate_interval",
                        raw,
                        "must be a whole number of seconds, at least 1",
                    ));
                }
            },
        };
        let defer_unknown = match opts.optional("defer_unknown") {
            None | Some("false") => false,
            Some("true") => true,
            Some(other) => return Err(invalid("defer_unknown", other, "must be true or false")),
        };

        Ok(Config {
            db_driver,
            db_socket: opts.required("db_socket")?.into(),
            db_name: opts.required("db_name")?.to_string(),
            db_user: opts.required("db_user")?.to_string(),
            db_password_file: opts.optional("db_password_file").map(PathBuf::from),
            db_credentials_table: opts.table("db_credentials_table", "mosquitto_credentials")?,
            db_token_secrets_table: opts.table("db_token_secrets_table", "mosquitto_token_secrets")?,
            token_username_prefix: token_username_prefix.to_string(),
            token_issuer: opts.required("token_issuer")?.to_string(),
            token_audience: opts.optional("token_audience").unwrap_or("mqtt").to_string(),
            revalidate_interval,
            defer_unknown,
        })
    }
}

#[derive(Debug, Error, PartialEq)]
pub(crate) enum ConfigError {
    #[error("missing required option plugin_opt_{0}")]
    Missing(&'static str),
    #[error("plugin_opt_{key} {value:?}: {reason}")]
    Invalid {
        key: &'static str,
        value: String,
        reason: &'static str,
    },
    #[error("unknown option plugin_opt_{0}")]
    Unknown(String),
    #[error("plugin_opt_{0} is set more than once")]
    Duplicate(String),
}

const KNOWN: &[&str] = &[
    "db_driver",
    "db_socket",
    "db_name",
    "db_user",
    "db_password_file",
    "db_credentials_table",
    "db_token_secrets_table",
    "token_username_prefix",
    "token_issuer",
    "token_audience",
    "revalidate_interval",
    "defer_unknown",
];

/// The options map, where an empty value counts as missing.
struct Opts<'a>(HashMap<&'a str, &'a str>);

impl<'a> Opts<'a> {
    fn optional(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).copied().filter(|v| !v.is_empty())
    }

    fn required(&self, key: &'static str) -> Result<&'a str, ConfigError> {
        self.optional(key).ok_or(ConfigError::Missing(key))
    }

    /// A table name. It goes into the SQL as text, so nothing but letters, digits and underscores gets through.
    fn table(&self, key: &'static str, default: &str) -> Result<String, ConfigError> {
        let name = self.optional(key).unwrap_or(default);
        let starts_with_digit = name.starts_with(|c: char| c.is_ascii_digit());
        let only_word_chars = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if starts_with_digit || !only_word_chars || name.len() > 63 {
            return Err(invalid(
                key,
                name,
                "must be letters, digits and underscores, not start with a digit, and be at most 63 long",
            ));
        }
        Ok(name.to_string())
    }
}

fn invalid(key: &'static str, value: &str, reason: &'static str) -> ConfigError {
    ConfigError::Invalid {
        key,
        value: value.to_string(),
        reason,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn minimal() -> Vec<(&'static str, &'static str)> {
        vec![
            ("db_driver", "mariadb"),
            ("db_socket", "/run/mysqld/mysqld.sock"),
            ("db_name", "app_db"),
            ("db_user", "mqtt_plugin"),
            ("token_issuer", "example.com"),
        ]
    }

    fn without(key: &str) -> Vec<(&'static str, &'static str)> {
        minimal().into_iter().filter(|(k, _)| *k != key).collect()
    }

    fn with(key: &'static str, value: &'static str) -> Vec<(&'static str, &'static str)> {
        let mut v = without(key);
        v.push((key, value));
        v
    }

    #[test]
    fn minimal_config_gets_the_documented_defaults() {
        let c = Config::from_pairs(minimal()).unwrap();
        assert_eq!(c.db_driver, DbDriver::MariaDb);
        assert_eq!(c.token_username_prefix, "web-");
        assert_eq!(c.token_audience, "mqtt");
        assert_eq!(c.revalidate_interval, 60);
        assert!(!c.defer_unknown);
        assert_eq!(c.db_password_file, None);
        assert_eq!(c.db_credentials_table, "mosquitto_credentials");
        assert_eq!(c.db_token_secrets_table, "mosquitto_token_secrets");
    }

    #[test]
    fn every_required_option_is_required() {
        for key in ["db_driver", "db_socket", "db_name", "db_user", "token_issuer"] {
            assert_eq!(
                Config::from_pairs(without(key)),
                Err(ConfigError::Missing(key)),
                "{key}"
            );
        }
    }

    #[test]
    fn an_empty_value_counts_as_missing() {
        assert_eq!(
            Config::from_pairs(with("token_issuer", "  ")),
            Err(ConfigError::Missing("token_issuer"))
        );
    }

    #[test]
    fn bad_values_are_rejected() {
        assert!(matches!(
            Config::from_pairs(with("db_driver", "sqlite")),
            Err(ConfigError::Invalid { .. })
        ));
        assert!(matches!(
            Config::from_pairs(with("defer_unknown", "yes")),
            Err(ConfigError::Invalid { .. })
        ));
        assert!(matches!(
            Config::from_pairs(with("revalidate_interval", "0")),
            Err(ConfigError::Invalid { .. })
        ));
        for table in ["my-logins", "app_db.logins", "2logins", "x; DROP", "a`b"] {
            assert!(
                matches!(
                    Config::from_pairs(with("db_credentials_table", table)),
                    Err(ConfigError::Invalid { .. })
                ),
                "{table}"
            );
        }
    }

    #[test]
    fn table_names_stop_at_63_characters() {
        let longest = "a".repeat(63);
        let too_long = "a".repeat(64);

        let mut ok = minimal();
        ok.push(("db_credentials_table", &longest));
        assert!(Config::from_pairs(ok).is_ok());

        let mut bad = minimal();
        bad.push(("db_credentials_table", &too_long));
        assert!(matches!(Config::from_pairs(bad), Err(ConfigError::Invalid { .. })));
    }

    #[test]
    fn unknown_and_duplicate_options_are_rejected() {
        let mut typo = minimal();
        typo.push(("defer_unkown", "true"));
        assert_eq!(
            Config::from_pairs(typo),
            Err(ConfigError::Unknown("defer_unkown".into()))
        );
        let mut twice = minimal();
        twice.push(("db_name", "other_db"));
        assert_eq!(Config::from_pairs(twice), Err(ConfigError::Duplicate("db_name".into())));
    }

    #[test]
    fn pgsql_and_true_parse() {
        let mut v = with("db_driver", "pgsql");
        v.push(("defer_unknown", "true"));
        v.push(("revalidate_interval", "5"));
        v.push(("db_credentials_table", "broker_logins"));
        v.push(("db_token_secrets_table", "broker_secrets"));
        let c = Config::from_pairs(v).unwrap();
        assert_eq!(c.db_driver, DbDriver::PgSql);
        assert!(c.defer_unknown);
        assert_eq!(c.revalidate_interval, 5);
        assert_eq!(c.db_credentials_table, "broker_logins");
        assert_eq!(c.db_token_secrets_table, "broker_secrets");
    }

    #[test]
    fn errors_read_well() {
        assert_eq!(
            ConfigError::Missing("token_issuer").to_string(),
            "missing required option plugin_opt_token_issuer"
        );
        assert_eq!(
            invalid("db_driver", "sqlite", "must be mariadb, mysql or pgsql").to_string(),
            r#"plugin_opt_db_driver "sqlite": must be mariadb, mysql or pgsql"#
        );
    }
}
