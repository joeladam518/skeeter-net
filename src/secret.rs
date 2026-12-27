//! The token secret: its key, its `kid`, and where it comes from.

use sha2::{Digest, Sha256};

/// The HMAC key and its id. `Debug` never shows the key.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret {
    kid: String,
    key: Vec<u8>,
}

impl Secret {
    /// The `secret` column, trimmed. `None` if it's empty.
    pub(crate) fn from_value(value: &str) -> Option<Secret> {
        let text = value.trim();
        if text.is_empty() {
            return None;
        }
        Some(Secret {
            kid: kid_of(text),
            key: text.as_bytes().to_vec(),
        })
    }

    pub(crate) fn kid(&self) -> &str {
        &self.kid
    }

    /// The raw HMAC key: the secret string's bytes, *not* base64-decoded.
    pub(crate) fn key(&self) -> &[u8] {
        &self.key
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secret")
            .field("kid", &self.kid)
            .field("key", &format_args!("<redacted>"))
            .finish()
    }
}

pub(crate) fn kid_of(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..16].to_string()
}

pub(crate) fn after_read<E>(current: Option<Secret>, read: Result<Option<String>, E>) -> Option<Secret> {
    match read {
        Ok(Some(value)) => Secret::from_value(&value),
        Ok(None) => None,
        Err(_) => current,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// FAKE test secret, made up for these tests. Not from any real deployment.
    pub(crate) const TEST_SECRET: &str = "not-a-real-secret-only-for-unit-tests-0000";

    /// Any error type works: `after_read` never looks inside it.
    type Read = Result<Option<String>, &'static str>;

    #[test]
    fn kid_is_16_hex_chars_of_sha256() {
        // sha256("abc") = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
        assert_eq!(kid_of("abc"), "ba7816bf8f01cfea");
    }

    #[test]
    fn values_are_trimmed_and_not_decoded() {
        let s = Secret::from_value("  abc\n").unwrap();
        assert_eq!(s.key(), b"abc");
        assert_eq!(s.kid(), "ba7816bf8f01cfea");
    }

    #[test]
    fn an_empty_value_is_no_secret() {
        assert_eq!(Secret::from_value(""), None);
        assert_eq!(Secret::from_value("\n \n"), None);
    }

    #[test]
    fn debug_hides_the_key() {
        let s = Secret::from_value(TEST_SECRET).unwrap();
        assert!(!format!("{s:?}").contains(TEST_SECRET));
    }

    #[test]
    fn kid_matches_the_fixture() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/token_secret_fixture.json")).unwrap();
        let secret = fixture["secret"].as_str().unwrap();
        let kid = fixture["kid"].as_str().unwrap();
        assert_eq!(kid_of(secret), kid);
        assert_eq!(Secret::from_value(secret).unwrap().kid(), kid);
    }

    fn test_secret() -> Option<Secret> {
        Secret::from_value(TEST_SECRET)
    }

    #[test]
    fn a_row_becomes_the_secret() {
        let read: Read = Ok(Some(format!("{TEST_SECRET}\n")));
        assert_eq!(after_read(None, read), test_secret());
    }

    #[test]
    fn no_row_or_an_empty_value_is_no_secret() {
        let none: Read = Ok(None);
        let empty: Read = Ok(Some("  \n".to_string()));
        assert_eq!(after_read(test_secret(), none), None);
        assert_eq!(after_read(test_secret(), empty), None);
    }

    #[test]
    fn an_error_keeps_the_current_secret() {
        let read: Read = Err("connection refused");
        assert_eq!(after_read(test_secret(), read), test_secret());
    }

    #[test]
    fn an_error_at_startup_is_still_no_secret() {
        let read: Read = Err("connection refused");
        assert_eq!(after_read(None, read), None);
    }
}
