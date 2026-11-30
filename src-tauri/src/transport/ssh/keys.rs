//! SSH key handling: create an Ed25519 key, read an existing key file, and describe the
//! public half. Private keys go to the OS keychain and nowhere else.

use std::sync::Arc;

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, HashAlg, PrivateKey, decode_secret_key};

use super::errors;
use crate::db::ssh_keys::{self, NewSshKey, SshKey};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::secrets::SecretStore;

/// The label of the key FleetPress creates for itself.
pub const APP_KEY_LABEL: &str = "FleetPress";
const KEY_COMMENT: &str = "fleetpress";

/// A key ready to be stored: the private half for the keychain, the rest for the database.
pub struct KeyMaterial {
    /// OpenSSH private key text, not encrypted. Goes to the keychain only.
    private_openssh: String,
    /// The one-line public key, as pasted into a hosting panel.
    pub public_key: String,
    pub fingerprint: String,
}

impl std::fmt::Debug for KeyMaterial {
    /// Never prints the private key.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("KeyMaterial")
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

fn describe(mut key: PrivateKey) -> AppResult<KeyMaterial> {
    let unreadable = |error: russh::keys::ssh_key::Error| errors::key_invalid(error.to_string());
    key.set_comment(KEY_COMMENT);
    Ok(KeyMaterial {
        private_openssh: key
            .to_openssh(LineEnding::LF)
            .map_err(unreadable)?
            .to_string(),
        public_key: key.public_key().to_openssh().map_err(unreadable)?,
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
    })
}

/// Creates a new Ed25519 key.
pub fn generate() -> AppResult<KeyMaterial> {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
        .map_err(|error| AppError::Internal(format!("could not create an SSH key: {error}")))?;
    describe(key)
}

/// Reads private key text (OpenSSH or PEM), decrypting it with `passphrase` if needed.
/// The passphrase is used here once and is not kept.
pub fn parse_private(text: &str, passphrase: Option<&str>) -> AppResult<PrivateKey> {
    let passphrase = passphrase.filter(|passphrase| !passphrase.is_empty());
    decode_secret_key(text.trim(), passphrase).map_err(|error| {
        use russh::keys::Error;
        match error {
            Error::KeyIsEncrypted => errors::key_needs_passphrase(),
            // A wrong passphrase shows up as a decryption or format failure of an encrypted key.
            _ if passphrase.is_some() || text.contains("ENCRYPTED") => {
                errors::key_needs_passphrase()
            }
            other => errors::key_invalid(other.to_string()),
        }
    })
}

async fn store(
    db: &Db,
    secrets: &dyn SecretStore,
    label: &str,
    material: KeyMaterial,
) -> AppResult<SshKey> {
    let new = NewSshKey {
        label: label.to_owned(),
        public_key: material.public_key,
        fingerprint: material.fingerprint,
    };
    let key = ssh_keys::insert(db, &new).await?;
    if let Err(error) = secrets.put(&key.keyring_ref, &material.private_openssh) {
        // Without the private half the record is useless: do not leave it behind.
        let _ = ssh_keys::delete(db, &key.id).await;
        return Err(error);
    }
    Ok(key)
}

/// The key FleetPress uses by default, created the first time it is needed.
pub async fn app_key(db: &Db, secrets: &dyn SecretStore) -> AppResult<SshKey> {
    if let Some(existing) = ssh_keys::list(db)
        .await?
        .into_iter()
        .find(|key| key.label == APP_KEY_LABEL)
    {
        return Ok(existing);
    }
    let key = store(db, secrets, APP_KEY_LABEL, generate()?).await?;
    tracing::info!(fingerprint = %key.fingerprint, "created the FleetPress SSH key");
    Ok(key)
}

/// Imports an existing private key. It is stored decrypted in the keychain (the keychain
/// is its protection from then on); the passphrase is never stored.
pub async fn import(
    db: &Db,
    secrets: &dyn SecretStore,
    label: &str,
    text: &str,
    passphrase: Option<&str>,
) -> AppResult<SshKey> {
    let material = describe(parse_private(text, passphrase)?)?;
    if let Some(existing) = ssh_keys::list(db)
        .await?
        .into_iter()
        .find(|key| key.fingerprint == material.fingerprint)
    {
        return Ok(existing);
    }
    store(db, secrets, label, material).await
}

/// Loads a key's private half from the keychain, ready to log in with.
pub async fn load_private(
    db: &Db,
    secrets: &dyn SecretStore,
    key_id: &str,
) -> AppResult<Arc<PrivateKey>> {
    let key = ssh_keys::get(db, key_id).await?;
    let text = secrets
        .get(&key.keyring_ref)?
        .ok_or_else(|| AppError::Keychain("the SSH key is missing from secure storage".into()))?;
    Ok(Arc::new(parse_private(&text, None)?))
}

/// Deletes a key from the database and the keychain.
pub async fn delete(db: &Db, secrets: &dyn SecretStore, key_id: &str) -> AppResult<()> {
    let key = db::ssh_keys::get(db, key_id).await?;
    secrets.delete(&key.keyring_ref)?;
    db::ssh_keys::delete(db, key_id).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;

    #[test]
    fn generates_a_usable_ed25519_key() {
        let material = generate().expect("generate");
        assert!(
            material.public_key.starts_with("ssh-ed25519 AAAA"),
            "{}",
            material.public_key
        );
        assert!(material.public_key.ends_with(" fleetpress"));
        assert!(material.fingerprint.starts_with("SHA256:"));
        assert!(
            material
                .private_openssh
                .starts_with("-----BEGIN OPENSSH PRIVATE KEY-----")
        );

        let parsed = parse_private(&material.private_openssh, None).expect("parse back");
        assert_eq!(
            parsed.fingerprint(HashAlg::Sha256).to_string(),
            material.fingerprint
        );
        assert_ne!(
            generate().expect("another").fingerprint,
            material.fingerprint,
            "keys are random"
        );
    }

    #[test]
    fn debug_output_never_shows_the_private_key() {
        let material = generate().expect("generate");
        let shown = format!("{material:?}");
        assert!(
            !shown.contains("PRIVATE KEY") && !shown.contains(&material.private_openssh[40..80])
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_private_key() {
        let public = generate().expect("generate").public_key;
        for text in ["", "hello", public.as_str()] {
            assert_eq!(
                parse_private(text, None).expect_err(text).code(),
                "ssh_key_invalid"
            );
        }
    }

    #[test]
    fn reads_a_passphrase_protected_key_only_with_the_right_passphrase() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("key");
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let encrypted = key
            .encrypt(&mut rand::rng(), "open sesame")
            .expect("encrypt")
            .to_openssh(LineEnding::LF)
            .expect("encode");

        assert_eq!(
            parse_private(&encrypted, None)
                .expect_err("no passphrase")
                .code(),
            "ssh_key_passphrase"
        );
        assert_eq!(
            parse_private(&encrypted, Some("wrong"))
                .expect_err("wrong passphrase")
                .code(),
            "ssh_key_passphrase"
        );
        let opened = parse_private(&encrypted, Some("open sesame")).expect("right passphrase");
        assert_eq!(opened.fingerprint(HashAlg::Sha256).to_string(), fingerprint);
    }

    #[tokio::test]
    async fn the_app_key_is_created_once_and_its_private_half_lives_only_in_the_keychain() {
        let db = Db::in_memory().await.expect("db");
        let secrets = MemoryStore::default();

        let key = app_key(&db, &secrets).await.expect("create");
        let again = app_key(&db, &secrets).await.expect("reuse");
        assert_eq!(key, again);
        assert_eq!(ssh_keys::list(&db).await.expect("list").len(), 1);

        let private = secrets.get(&key.keyring_ref).expect("get").expect("stored");
        assert!(private.contains("PRIVATE KEY"));
        // Nothing private in the database row or in what the frontend receives.
        let row = format!("{key:?}");
        let json = serde_json::to_string(&key).expect("json");
        assert!(
            !row.contains("PRIVATE KEY")
                && !json.contains("PRIVATE KEY")
                && !json.contains("keyringRef")
        );

        let loaded = load_private(&db, &secrets, &key.id).await.expect("load");
        assert_eq!(
            loaded.fingerprint(HashAlg::Sha256).to_string(),
            key.fingerprint
        );
    }

    #[tokio::test]
    async fn imports_a_protected_key_without_keeping_the_passphrase() {
        let db = Db::in_memory().await.expect("db");
        let secrets = MemoryStore::default();
        let original = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("key");
        let encrypted = original
            .encrypt(&mut rand::rng(), "open sesame")
            .expect("encrypt")
            .to_openssh(LineEnding::LF)
            .expect("encode");

        let key = import(
            &db,
            &secrets,
            "My laptop key",
            &encrypted,
            Some("open sesame"),
        )
        .await
        .expect("import");
        assert_eq!(key.label, "My laptop key");
        assert_eq!(
            key.fingerprint,
            original.fingerprint(HashAlg::Sha256).to_string()
        );
        let stored = secrets.get(&key.keyring_ref).expect("get").expect("stored");
        assert!(!stored.contains("open sesame"));
        load_private(&db, &secrets, &key.id)
            .await
            .expect("usable without the passphrase");

        // Importing the same key again does not make a second copy.
        let same = import(&db, &secrets, "Again", &encrypted, Some("open sesame"))
            .await
            .expect("import again");
        assert_eq!(same.id, key.id);

        delete(&db, &secrets, &key.id).await.expect("delete");
        assert_eq!(secrets.get(&key.keyring_ref).expect("get"), None);
        assert_eq!(
            import(&db, &secrets, "Bad", &encrypted, Some("nope"))
                .await
                .expect_err("wrong")
                .code(),
            "ssh_key_passphrase"
        );
    }
}
