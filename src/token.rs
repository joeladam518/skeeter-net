//! Token logins: checking a JWT against the current secret.

use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use thiserror::Error;

use crate::acl::{Acl, Rule};
use crate::secret::Secret;

/// Seconds of clock skew allowed on `exp`.
pub(crate) const LEEWAY: u64 = 60;

#[derive(Debug, Error, PartialEq)]
pub(crate) enum TokenError {
    #[error("the token header can't be read")]
    Header,
    #[error("the token's alg isn't HS256")]
    Alg,
    #[error("the token's typ isn't JWT")]
    Typ,
    #[error("the token's kid isn't the current secret's")]
    Kid,
    #[error("the token is invalid: {0}")]
    Invalid(String),
}

/// The claims we read. serde ignores any others, so the web app can add one without a plugin release.
#[derive(Deserialize)]
struct Claims {
    exp: u64,
    iat: Option<u64>,
    acl: Vec<Rule>,
}

/// What a valid token gives the client.
#[derive(Debug, PartialEq)]
pub(crate) struct VerifiedToken {
    pub exp: u64,
    pub iat: Option<u64>,
    pub acl: Acl,
}

/// Check `token` for the CONNECT `username`. Any failure is a refused login.
pub(crate) fn verify(
    token: &str,
    username: &str,
    secret: &Secret,
    issuer: &str,
    audience: &str,
) -> Result<VerifiedToken, TokenError> {
    let header = decode_header(token).map_err(|_| TokenError::Header)?;
    if header.alg != Algorithm::HS256 {
        return Err(TokenError::Alg);
    }
    if header.typ.as_deref() != Some("JWT") {
        return Err(TokenError::Typ);
    }
    if header.kid.as_deref() != Some(secret.kid()) {
        return Err(TokenError::Kid);
    }

    let mut v = Validation::new(Algorithm::HS256);
    v.set_issuer(&[issuer]);
    v.set_audience(&[audience]);
    v.sub = Some(username.to_string());
    v.leeway = LEEWAY;
    v.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

    let data = decode::<Claims>(token, &DecodingKey::from_secret(secret.key()), &v)
        .map_err(|e| TokenError::Invalid(reason(&e)))?;
    Ok(VerifiedToken {
        exp: data.claims.exp,
        iat: data.claims.iat,
        acl: Acl::from_rules(data.claims.acl),
    })
}

/// Why `decode` refused the token, safe to log. A JSON error can quote the claims, so it gets a fixed text.
fn reason(e: &jsonwebtoken::errors::Error) -> String {
    match e.kind() {
        ErrorKind::Json(_) => "the claims can't be read".to_string(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::secret::tests::TEST_SECRET;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;

    pub(crate) fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    pub(crate) fn secret() -> Secret {
        Secret::from_value(TEST_SECRET).unwrap()
    }

    /// Sign `claims` the way the issuing app does.
    pub(crate) fn sign(alg: Algorithm, kid: &str, key: &[u8], claims: serde_json::Value) -> String {
        let mut h = Header::new(alg);
        h.kid = Some(kid.to_string());
        encode(&h, &claims, &EncodingKey::from_secret(key)).unwrap()
    }

    pub(crate) fn claims(sub: &str, exp: u64) -> serde_json::Value {
        json!({
            "iss": "example.com",
            "aud": "mqtt",
            "sub": sub,
            "iat": exp.saturating_sub(86_400),
            "exp": exp,
            "acl": [{"pattern": "home/#", "access": "read"}],
        })
    }

    pub(crate) fn good_token(sub: &str, exp: u64) -> String {
        let s = secret();
        sign(Algorithm::HS256, s.kid(), s.key(), claims(sub, exp))
    }

    fn check(token: &str, user: &str) -> Result<VerifiedToken, TokenError> {
        verify(token, user, &secret(), "example.com", "mqtt")
    }

    #[test]
    fn a_valid_token_is_accepted_with_its_acl() {
        let exp = now() + 3600;
        let t = check(&good_token("web-42", exp), "web-42").unwrap();
        assert_eq!(t.exp, exp);
        assert_eq!(t.iat, Some(exp - 86_400));
        assert_eq!(t.acl, Acl::parse(r#"[{"pattern":"home/#","access":"read"}]"#).unwrap());
    }

    #[test]
    fn unknown_claims_are_ignored() {
        let s = secret();
        let mut c = claims("web-42", now() + 3600);
        c["jti"] = json!("a-claim-added-later");
        assert!(check(&sign(Algorithm::HS256, s.kid(), s.key(), c), "web-42").is_ok());
    }

    #[test]
    fn an_expired_token_is_refused_but_leeway_applies() {
        assert!(matches!(
            check(&good_token("web-42", now() - 120), "web-42"),
            Err(TokenError::Invalid(_))
        ));
        assert!(check(&good_token("web-42", now() - 30), "web-42").is_ok());
    }

    #[test]
    fn wrong_iss_aud_or_sub_is_refused() {
        let s = secret();
        let mut c = claims("web-42", now() + 3600);
        c["iss"] = json!("evil.example");
        assert!(check(&sign(Algorithm::HS256, s.kid(), s.key(), c), "web-42").is_err());
        let mut c = claims("web-42", now() + 3600);
        c["aud"] = json!("not-mqtt");
        assert!(check(&sign(Algorithm::HS256, s.kid(), s.key(), c), "web-42").is_err());
        assert!(check(&good_token("web-42", now() + 3600), "web-7").is_err());
    }

    #[test]
    fn a_bad_acl_claim_refuses_the_token() {
        let s = secret();
        let mut c = claims("web-42", now() + 3600);
        c["acl"] = json!([{"pattern": "a", "access": "admin"}]);
        assert_eq!(
            check(&sign(Algorithm::HS256, s.kid(), s.key(), c), "web-42"),
            Err(TokenError::Invalid("the claims can't be read".to_string()))
        );
    }

    #[test]
    fn alg_none_is_refused() {
        // {"alg":"none","typ":"JWT","kid":"x"} . {"sub":"web-42"} . (no signature)
        let t = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIiwia2lkIjoieCJ9.eyJzdWIiOiJ3ZWItNDIifQ.";
        assert_eq!(check(t, "web-42"), Err(TokenError::Header));
    }

    #[test]
    fn another_algorithm_is_refused_before_the_signature() {
        let s = secret();
        let t = sign(Algorithm::HS384, s.kid(), s.key(), claims("web-42", now() + 3600));
        assert_eq!(check(&t, "web-42"), Err(TokenError::Alg));
    }

    #[test]
    fn a_stale_kid_is_refused() {
        let s = secret();
        let t = sign(
            Algorithm::HS256,
            "0000000000000000",
            s.key(),
            claims("web-42", now() + 3600),
        );
        assert_eq!(check(&t, "web-42"), Err(TokenError::Kid));
    }

    #[test]
    fn a_bad_signature_is_refused() {
        let s = secret();
        let t = sign(
            Algorithm::HS256,
            s.kid(),
            b"some-other-key",
            claims("web-42", now() + 3600),
        );
        assert!(matches!(check(&t, "web-42"), Err(TokenError::Invalid(_))));
    }

    #[test]
    fn garbage_is_refused() {
        assert_eq!(check("not.a.jwt", "web-42"), Err(TokenError::Header));
        assert_eq!(check("", "web-42"), Err(TokenError::Header));
    }

    #[test]
    fn the_fixture_token_verifies() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/token_secret_fixture.json")).unwrap();
        let secret = Secret::from_value(fixture["secret"].as_str().unwrap()).unwrap();
        let token = fixture["token"].as_str().unwrap();
        let verified = verify(token, "web-42", &secret, "example.com", "mqtt").unwrap();
        assert_eq!(verified.exp, 4_102_444_800);
        assert_eq!(
            verified.acl,
            Acl::parse(r#"[{"pattern":"sensors/#","access":"read"}]"#).unwrap()
        );
    }
}
