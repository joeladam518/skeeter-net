//! Password checks: constant-time SHA-256 comparison against 64 lowercase hex characters.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Does `password` match the stored 64-char lowercase hex SHA-256 `stored_hash`?
///
/// Any malformed, wrong-length, or uppercase hash returns `false` (fail closed).
pub(crate) fn verify(password: &str, stored_hash: &str) -> bool {
    let Some(expected) = parse_sha256_hex(stored_hash) else {
        return false;
    };
    let actual: [u8; 32] = Sha256::digest(password.as_bytes()).into();
    bool::from(actual.ct_eq(&expected))
}

/// Strictly decode 64 lowercase ASCII hex characters into 32 bytes.
fn parse_sha256_hex(hex: &str) -> Option<[u8; 32]> {
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    if !rest.is_empty() || pairs.len() != 32 {
        return None;
    }
    let mut out = [0u8; 32];
    for (slot, &[hi, lo]) in out.iter_mut().zip(pairs) {
        *slot = (hex_nibble(hi)? << 4) | hex_nibble(lo)?;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Compute the contract's 64-char lowercase hex SHA-256 hash, for unit tests.
    pub(crate) fn hash(password: &str) -> String {
        let digest = Sha256::digest(password.as_bytes());
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn a_matching_password_verifies() {
        let stored = hash("not-a-real-device-secret-00000000");
        assert!(verify("not-a-real-device-secret-00000000", &stored));
    }

    #[test]
    fn a_wrong_password_fails() {
        let stored = hash("not-a-real-device-secret-00000000");
        assert!(!verify("wrong-secret", &stored));
    }

    #[test]
    fn uppercase_and_whitespace_are_rejected() {
        let stored = hash("test");
        assert!(!verify("test", &stored.to_uppercase()));
        assert!(!verify("test", &format!("{stored}\n")));
        assert!(!verify("test", &format!(" {stored}")));
    }

    #[test]
    fn malformed_and_wrong_length_hashes_fail() {
        let stored = hash("test");
        assert!(!verify("test", ""));
        assert!(!verify("test", &stored[..63]));
        assert!(!verify("test", &format!("{stored}0")));
        assert!(!verify("test", &"z".repeat(64)));
        assert!(!verify(
            "test",
            "$2y$12$fake-bcrypt-hash-for-unit-test-only-0000000000000000000"
        ));
    }

    #[test]
    fn a_single_flipped_hex_character_fails() {
        let mut flipped = hash("test");
        let last = if flipped.ends_with('0') { '1' } else { '0' };
        flipped.pop();
        flipped.push(last);
        assert!(!verify("test", &flipped));
    }

    #[test]
    fn the_php_fixture_verifies() {
        let stored = include_str!("../tests/fixtures/sha256_password.txt").trim();
        assert_eq!(stored.len(), 64);
        assert!(verify("test", stored));
        assert!(!verify("nope", stored));
    }
}
