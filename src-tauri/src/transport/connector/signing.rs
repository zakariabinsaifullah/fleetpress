//! Request signing for the connector (docs/PLAN.md §4.1, version `FP1`).
//!
//! Every request except pairing carries an Ed25519 signature over a canonical description
//! of the request. The private key is created here, kept in the OS keychain, and never
//! leaves this computer; the site only ever has the public key.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ed25519_dalek::{Signer as _, SigningKey};
use sha2::{Digest as _, Sha256};

use crate::error::{AppError, AppResult};

pub const VERSION: &str = "FP1";
pub const HEADER_KEY_ID: &str = "X-FP-Key-Id";
pub const HEADER_TIMESTAMP: &str = "X-FP-Timestamp";
pub const HEADER_NONCE: &str = "X-FP-Nonce";
pub const HEADER_SIGNATURE: &str = "X-FP-Signature";

/// A site's signing key. One key per site, so a key is only ever valid for one site.
pub struct ConnectorKey {
    signing: SigningKey,
}

impl std::fmt::Debug for ConnectorKey {
    /// Never prints the key.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectorKey")
            .field("public_key", &self.public_key_base64())
            .finish_non_exhaustive()
    }
}

impl ConnectorKey {
    /// Creates a new random key.
    pub fn generate() -> Self {
        let mut seed = [0u8; 32];
        rand::fill(&mut seed);
        Self {
            signing: SigningKey::from_bytes(&seed),
        }
    }

    /// The private key as text, for the keychain only.
    pub fn to_secret(&self) -> String {
        STANDARD.encode(self.signing.to_bytes())
    }

    /// Reads a key back from the keychain.
    pub fn from_secret(secret: &str) -> AppResult<Self> {
        let bytes = STANDARD
            .decode(secret.trim())
            .ok()
            .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
        match bytes {
            Some(seed) => Ok(Self {
                signing: SigningKey::from_bytes(&seed),
            }),
            None => Err(AppError::Keychain(
                "the connector key in secure storage is damaged".into(),
            )),
        }
    }

    /// The public half, as sent to the site when pairing.
    pub fn public_key_base64(&self) -> String {
        STANDARD.encode(self.signing.verifying_key().to_bytes())
    }

    /// Signs a canonical string. Returns the signature as standard base64.
    pub fn sign(&self, canonical: &str) -> String {
        STANDARD.encode(self.signing.sign(canonical.as_bytes()).to_bytes())
    }
}

/// Percent-encodes everything except the unreserved characters of RFC 3986
/// (`A-Z a-z 0-9 - . _ ~`), exactly like PHP's `rawurlencode()`.
pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Query parameters sorted by name then value, each side percent-encoded, joined with `&`.
/// The `rest_route` parameter of the fallback URL style is never part of this.
pub fn canonical_query(query: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(&str, &str)> = query.to_vec();
    pairs.sort_by(|a, b| {
        a.0.as_bytes()
            .cmp(b.0.as_bytes())
            .then(a.1.as_bytes().cmp(b.1.as_bytes()))
    });
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The text that is signed. Lines joined with `\n`:
/// `FP1`, METHOD, route, sorted query, timestamp, nonce, hex(sha256(body)).
pub fn canonical_string(
    method: &str,
    route: &str,
    query: &[(&str, &str)],
    timestamp: &str,
    nonce: &str,
    body: &[u8],
) -> String {
    let body_hash: String = Sha256::digest(body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    [
        VERSION,
        &method.to_uppercase(),
        route,
        &canonical_query(query),
        timestamp,
        nonce,
        &body_hash,
    ]
    .join("\n")
}

/// The four headers that authenticate one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedHeaders {
    pub key_id: String,
    pub timestamp: String,
    pub nonce: String,
    pub signature: String,
}

/// Signs one request with the current time and a fresh random nonce.
pub fn sign_request(
    key: &ConnectorKey,
    key_id: &str,
    method: &str,
    route: &str,
    query: &[(&str, &str)],
    body: &[u8],
) -> SignedHeaders {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
        .to_string();
    let mut random = [0u8; 16];
    rand::fill(&mut random);
    let nonce = URL_SAFE_NO_PAD.encode(random);
    let signature = key.sign(&canonical_string(
        method, route, query, &timestamp, &nonce, body,
    ));
    SignedHeaders {
        key_id: key_id.to_owned(),
        timestamp,
        nonce,
        signature,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// The vectors shared with the PHP plugin's tests.
    const VECTORS: &str = include_str!("../../../../dev/fixtures/signing-vectors.json");

    #[derive(Deserialize)]
    struct Vectors {
        seed: String,
        public_key: String,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        method: String,
        route: String,
        query: Vec<(String, String)>,
        timestamp: String,
        nonce: String,
        body: String,
        canonical: String,
        signature: String,
    }

    #[test]
    fn matches_the_shared_test_vectors() {
        let vectors: Vectors = serde_json::from_str(VECTORS).expect("vectors");
        let key = ConnectorKey::from_secret(&vectors.seed).expect("key");
        assert_eq!(key.public_key_base64(), vectors.public_key);
        assert!(vectors.cases.len() >= 5);

        for case in &vectors.cases {
            let query: Vec<(&str, &str)> = case
                .query
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect();
            let canonical = canonical_string(
                &case.method,
                &case.route,
                &query,
                &case.timestamp,
                &case.nonce,
                case.body.as_bytes(),
            );
            assert_eq!(canonical, case.canonical, "canonical string: {}", case.name);
            assert_eq!(
                key.sign(&canonical),
                case.signature,
                "signature: {}",
                case.name
            );
        }
    }

    #[test]
    fn encodes_like_php_rawurlencode() {
        assert_eq!(percent_encode("AZaz09-._~"), "AZaz09-._~");
        assert_eq!(percent_encode("a b&c=d/é+"), "a%20b%26c%3Dd%2F%C3%A9%2B");
        assert_eq!(canonical_query(&[]), "");
        assert_eq!(
            canonical_query(&[("b", "2"), ("a", "2"), ("a", "10")]),
            "a=10&a=2&b=2"
        );
    }

    #[test]
    fn every_request_gets_a_fresh_nonce_and_the_current_time() {
        let key = ConnectorKey::generate();
        let first = sign_request(&key, "key-1", "GET", "/fleetpress/v1/info", &[], b"");
        let second = sign_request(&key, "key-1", "GET", "/fleetpress/v1/info", &[], b"");
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.signature, second.signature);
        assert_eq!(
            first.nonce.len(),
            22,
            "16 random bytes as base64url without padding"
        );
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_secs();
        assert!(
            first
                .timestamp
                .parse::<u64>()
                .expect("number")
                .abs_diff(now)
                <= 2
        );
    }

    #[test]
    fn a_key_survives_the_keychain_round_trip_and_never_prints_itself() {
        let key = ConnectorKey::generate();
        let restored = ConnectorKey::from_secret(&key.to_secret()).expect("restore");
        assert_eq!(restored.public_key_base64(), key.public_key_base64());
        assert_ne!(
            ConnectorKey::generate().public_key_base64(),
            key.public_key_base64()
        );
        assert!(!format!("{key:?}").contains(&key.to_secret()));
        for damaged in ["", "not base64!", "c2hvcnQ="] {
            assert_eq!(
                ConnectorKey::from_secret(damaged)
                    .expect_err(damaged)
                    .code(),
                "keychain"
            );
        }
    }
}
