//! Secrets live only in the OS keychain (macOS Keychain, Windows Credential Manager,
//! Secret Service on Linux). SQLite stores a *reference* to a secret, never the secret.
//!
//! Secrets are never logged and never sent to the frontend.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{AppError, AppResult};

/// The keychain service name every FleetPress secret is stored under.
const SERVICE: &str = "FleetPress";
const MAX_REFERENCE_LENGTH: usize = 128;

/// A place to keep secrets, addressed by reference (for example `ssh-key:<id>`).
pub trait SecretStore: Send + Sync {
    /// Saves a secret, replacing any secret already stored under this reference.
    fn put(&self, reference: &str, secret: &str) -> AppResult<()>;
    /// Reads a secret. `None` means nothing is stored under this reference.
    fn get(&self, reference: &str) -> AppResult<Option<String>>;
    /// Deletes a secret. Deleting one that does not exist is not an error.
    fn delete(&self, reference: &str) -> AppResult<()>;
}

/// References are short lowercase identifiers such as `ssh-key:0193…` or `connector:0193…`.
fn validate_reference(reference: &str) -> AppResult<()> {
    let allowed = |c: char| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '.' | '_' | '-')
    };
    if reference.is_empty()
        || reference.len() > MAX_REFERENCE_LENGTH
        || !reference.chars().all(allowed)
    {
        return Err(AppError::Internal(format!(
            "invalid secret reference: {reference:?}"
        )));
    }
    Ok(())
}

/// The real store, backed by the OS keychain.
#[derive(Debug, Default)]
pub struct KeychainStore;

impl KeychainStore {
    fn entry(reference: &str) -> AppResult<keyring::Entry> {
        validate_reference(reference)?;
        keyring::Entry::new(SERVICE, reference).map_err(map_keyring_error)
    }
}

fn map_keyring_error(error: keyring::Error) -> AppError {
    use keyring::Error;
    // Keychain errors describe the failure, not the secret, except for the two variants
    // that carry the stored bytes. Those are reported without their contents.
    match error {
        Error::NoDefaultStore | Error::NoStorageAccess(_) => {
            AppError::KeychainUnavailable(error.to_string())
        }
        Error::BadEncoding(_) => AppError::Keychain("the stored secret is not valid text".into()),
        Error::BadDataFormat(_, cause) => {
            AppError::Keychain(format!("the stored secret is damaged: {cause}"))
        }
        other => AppError::Keychain(other.to_string()),
    }
}

impl SecretStore for KeychainStore {
    fn put(&self, reference: &str, secret: &str) -> AppResult<()> {
        Self::entry(reference)?
            .set_password(secret)
            .map_err(map_keyring_error)
    }

    fn get(&self, reference: &str) -> AppResult<Option<String>> {
        match Self::entry(reference)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_keyring_error(error)),
        }
    }

    fn delete(&self, reference: &str) -> AppResult<()> {
        match Self::entry(reference)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(map_keyring_error(error)),
        }
    }
}

/// An in-memory store for tests. Nothing leaves the process.
#[derive(Debug, Default)]
pub struct MemoryStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, HashMap<String, String>>> {
        self.secrets
            .lock()
            .map_err(|_| AppError::Internal("secret store lock is poisoned".into()))
    }
}

impl SecretStore for MemoryStore {
    fn put(&self, reference: &str, secret: &str) -> AppResult<()> {
        validate_reference(reference)?;
        self.lock()?.insert(reference.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, reference: &str) -> AppResult<Option<String>> {
        validate_reference(reference)?;
        Ok(self.lock()?.get(reference).cloned())
    }

    fn delete(&self, reference: &str) -> AppResult<()> {
        validate_reference(reference)?;
        self.lock()?.remove(reference);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The behaviour every `SecretStore` must have.
    fn exercise(store: &dyn SecretStore, reference: &str) {
        store.delete(reference).expect("clean start");
        assert_eq!(store.get(reference).expect("get missing"), None);

        store.put(reference, "first").expect("put");
        assert_eq!(store.get(reference).expect("get"), Some("first".to_owned()));

        store.put(reference, "second").expect("replace");
        assert_eq!(
            store.get(reference).expect("get replaced"),
            Some("second".to_owned())
        );

        store.delete(reference).expect("delete");
        assert_eq!(store.get(reference).expect("get deleted"), None);
        store.delete(reference).expect("deleting twice is fine");
    }

    #[test]
    fn memory_store_round_trip() {
        exercise(&MemoryStore::default(), "ssh-key:test");
    }

    #[test]
    fn memory_store_keeps_references_apart() {
        let store = MemoryStore::default();
        store.put("ssh-key:a", "one").expect("put a");
        store.put("ssh-key:b", "two").expect("put b");
        store.delete("ssh-key:a").expect("delete a");
        assert_eq!(
            store.get("ssh-key:b").expect("get b"),
            Some("two".to_owned())
        );
    }

    #[test]
    fn rejects_malformed_references() {
        let store = MemoryStore::default();
        for reference in [
            "",
            "Has Spaces",
            "UPPER",
            "semi;colon",
            &"x".repeat(MAX_REFERENCE_LENGTH + 1),
        ] {
            assert!(
                store.put(reference, "secret").is_err(),
                "{reference:?} should be rejected"
            );
            assert!(
                KeychainStore::entry(reference).is_err(),
                "{reference:?} should be rejected"
            );
        }
    }

    #[test]
    fn errors_never_include_the_secret() {
        let error = map_keyring_error(keyring::Error::BadEncoding(b"hunter2".to_vec()));
        assert!(!format!("{error:?}").contains("hunter2"));
        assert!(
            !serde_json::to_string(&error)
                .expect("serializes")
                .contains("hunter2")
        );
    }

    /// Talks to the real OS keychain, so it is not part of the normal test run:
    /// `cargo test -p fleetpress keychain_round_trip -- --ignored`
    #[test]
    #[ignore = "uses the real OS keychain"]
    fn keychain_round_trip() {
        exercise(&KeychainStore, "test:round-trip");
    }
}
