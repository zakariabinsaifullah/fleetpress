//! The steps of connecting a site over SSH, one function per wizard step:
//! server details → trust the server → install the key → find WP-CLI and WordPress.

use serde::Serialize;

use super::client::{ServerKey, SshAuth, SshSession, scan_server_key};
use super::command::RemotePath;
use super::connect::{SshPool, target_of, trusted_fingerprint};
use super::discover::{self, WpCandidate};
use super::wpcli::{self, ServerInfo};
use super::{errors, keys, setup};
use crate::db::sites::{ConnectionStatus, Site};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};
use crate::secrets::SecretStore;
use crate::sites::validate;
use crate::transport::ConnectionMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HostKeyStatus {
    /// FleetPress has never connected to this server. The user must decide to trust it.
    New,
    /// The server shows the key that was trusted before.
    Trusted,
    /// The server shows a different key than the trusted one. Connections are blocked.
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostKeyScan {
    pub status: HostKeyStatus,
    pub key_type: String,
    pub fingerprint: String,
    /// The fingerprint trusted earlier, when it differs from the one shown now.
    pub trusted_fingerprint: Option<String>,
}

async fn ssh_site(db: &Db, site_id: &str) -> AppResult<Site> {
    let site = db::sites::get(db, site_id).await?;
    if site.connection_mode != ConnectionMode::Ssh {
        return Err(AppError::NotSupported {
            mode: site.connection_mode,
            feature: "SSH setup".into(),
        });
    }
    Ok(site)
}

fn required(code: &'static str, message: &str) -> AppError {
    AppError::Validation {
        code,
        message: message.to_owned(),
    }
}

/// Where and as whom to log in, as typed in step 1.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerDetails {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// A key imported by the user. Without it the FleetPress key is used.
    #[serde(default)]
    pub key_id: Option<String>,
}

/// Step 1: where to log in. Uses the FleetPress key unless another key is chosen.
pub async fn save_server(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
    server: &ServerDetails,
) -> AppResult<Site> {
    let site = ssh_site(db, site_id).await?;
    let (host, port, user, key_id) = (
        server.host.as_str(),
        server.port,
        server.user.as_str(),
        server.key_id.as_deref(),
    );
    let host = validate::ssh_host(Some(host))?.ok_or_else(|| {
        required(
            code::INVALID_SSH_HOST,
            "Enter the server name, for example ssh.example.com.",
        )
    })?;
    let user = validate::ssh_user(Some(user))?.ok_or_else(|| {
        required(
            code::INVALID_SSH_USER,
            "Enter the SSH username from your hosting panel.",
        )
    })?;
    let port = validate::ssh_port(Some(port))?.unwrap_or(22);
    let key_id = match key_id {
        Some(key_id) => db::ssh_keys::get(db, key_id).await?.id,
        None => keys::app_key(db, secrets).await?.id,
    };

    let moved = site.ssh_host.as_deref() != Some(host.as_str())
        || site.ssh_port != port
        || site.ssh_user.as_deref() != Some(user.as_str());
    db::sites::set_ssh_server(db, site_id, &host, port, &user, &key_id).await?;
    if moved {
        // A different server or account: what was found on the old one no longer applies.
        db::sites::set_ssh_wordpress(db, site_id, None, None).await?;
        db::sites::set_connection_status(db, site_id, ConnectionStatus::Pending).await?;
    }
    pool.forget(site_id).await;
    db::sites::get(db, site_id).await
}

fn compare(shown: ServerKey, trusted: Option<String>) -> HostKeyScan {
    let status = match &trusted {
        None => HostKeyStatus::New,
        Some(trusted) if *trusted == shown.fingerprint => HostKeyStatus::Trusted,
        Some(_) => HostKeyStatus::Changed,
    };
    HostKeyScan {
        trusted_fingerprint: if status == HostKeyStatus::Changed {
            trusted
        } else {
            None
        },
        status,
        key_type: shown.key_type,
        fingerprint: shown.fingerprint,
    }
}

/// Step 2a: asks the server who it is and compares that with what was trusted before.
pub async fn scan_host(db: &Db, site_id: &str) -> AppResult<HostKeyScan> {
    let target = target_of(&ssh_site(db, site_id).await?)?;
    let shown = scan_server_key(&target.host, target.port).await?;
    Ok(compare(shown, trusted_fingerprint(db, &target).await?))
}

/// Step 2b: the user looked at `fingerprint` and chose to trust it.
///
/// The server is asked again, and it must still show exactly that fingerprint. A key that
/// differs from one trusted earlier is only accepted when `replace_changed` is set, which
/// the UI does after a separate, explicit confirmation.
pub async fn trust_host(
    db: &Db,
    pool: &SshPool,
    site_id: &str,
    fingerprint: &str,
    replace_changed: bool,
) -> AppResult<HostKeyScan> {
    let target = target_of(&ssh_site(db, site_id).await?)?;
    let shown = scan_server_key(&target.host, target.port).await?;
    if shown.fingerprint != fingerprint {
        return Err(errors::host_key_changed(fingerprint, &shown.fingerprint));
    }
    match trusted_fingerprint(db, &target).await? {
        Some(trusted) if trusted == fingerprint => {}
        Some(trusted) if !replace_changed => {
            return Err(errors::host_key_changed(&trusted, fingerprint));
        }
        Some(trusted) => {
            tracing::warn!(host = %target.host, port = target.port, old = %trusted, new = %fingerprint, "the user replaced a changed host key");
            db::known_hosts::forget(db, &target.host, target.port).await?;
            db::known_hosts::trust(db, &target.host, target.port, &shown.key_type, fingerprint)
                .await?;
        }
        None => {
            db::known_hosts::trust(db, &target.host, target.port, &shown.key_type, fingerprint)
                .await?;
        }
    }
    pool.forget(site_id).await;
    Ok(compare(shown, Some(fingerprint.to_owned())))
}

/// The public key to add to the hosting account for this site.
pub async fn public_key(
    db: &Db,
    secrets: &dyn SecretStore,
    site_id: &str,
) -> AppResult<db::ssh_keys::SshKey> {
    match ssh_site(db, site_id).await?.ssh_key_id {
        Some(key_id) => db::ssh_keys::get(db, &key_id).await,
        None => keys::app_key(db, secrets).await,
    }
}

/// Step 3 (b): logs in once with the SSH password and adds the key to the account.
/// The password is used for this one login and is not stored or logged.
pub async fn install_key_with_password(
    db: &Db,
    secrets: &dyn SecretStore,
    site_id: &str,
    password: &str,
) -> AppResult<()> {
    let site = ssh_site(db, site_id).await?;
    let target = target_of(&site)?;
    let key = public_key(db, secrets, site_id).await?;
    let trusted = trusted_fingerprint(db, &target).await?;
    let session = SshSession::connect(
        &target,
        &SshAuth::Password(password.to_owned()),
        trusted.as_deref(),
    )
    .await?;
    let installed = setup::install_public_key(&session, &key.public_key).await;
    session.close().await;
    installed
}

/// Step 3 check and step 4a: logs in with the key and looks at what the server offers.
pub async fn check_server(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
) -> AppResult<ServerInfo> {
    let site = ssh_site(db, site_id).await?;
    // A fresh login, so a key that was only just added is picked up.
    pool.forget(site_id).await;
    let session = pool.session(db, secrets, &site).await?;
    wpcli::inspect(&session).await
}

/// Step 4a: "Install WP-CLI for me".
pub async fn install_wp_cli(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
) -> AppResult<ServerInfo> {
    let site = ssh_site(db, site_id).await?;
    let session = pool.session(db, secrets, &site).await?;
    wpcli::install(&session).await?;
    wpcli::inspect(&session).await
}

/// Step 4b: looks for WordPress folders on the server.
pub async fn find_wordpress(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
) -> AppResult<Vec<WpCandidate>> {
    let site = ssh_site(db, site_id).await?;
    let session = pool.session(db, secrets, &site).await?;
    let info = wpcli::inspect(&session).await?;
    discover::find_wordpress(&session, info.usable_wp_cli(), info.is_root, &site.url).await
}

/// Step 4c: the user picked (or typed) the WordPress folder.
pub async fn choose_wordpress(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
    path: &str,
) -> AppResult<Site> {
    let site = ssh_site(db, site_id).await?;
    let folder = RemotePath::parse(path)?;
    let session = pool.session(db, secrets, &site).await?;
    if !discover::is_wordpress_folder(&session, &folder).await? {
        return Err(errors::command_failed(
            1,
            "",
            "This does not seem to be a WordPress installation.",
        ));
    }
    let info = wpcli::inspect(&session).await?;
    if info.php_version.is_none() {
        return Err(errors::php_missing(None));
    }
    let wp_cli = info
        .usable_wp_cli()
        .ok_or_else(|| errors::command_failed(127, "", "wp: command not found"))?;
    db::sites::set_ssh_wordpress(
        db,
        site_id,
        Some(&folder.to_string()),
        Some(wp_cli.as_str()),
    )
    .await?;
    db::sites::get(db, site_id).await
}

/// "Remove FleetPress from this server": deletes `~/.fleetpress` and the key's line in
/// `authorized_keys`. The site stays in FleetPress but has to be connected again.
pub async fn remove_from_server(
    db: &Db,
    secrets: &dyn SecretStore,
    pool: &SshPool,
    site_id: &str,
) -> AppResult<Site> {
    let site = ssh_site(db, site_id).await?;
    let key = public_key(db, secrets, site_id).await?;
    let session = pool.session(db, secrets, &site).await?;
    setup::remove_from_server(&session, &key.public_key).await?;
    pool.forget(site_id).await;
    db::sites::set_ssh_wordpress(db, site_id, None, None).await?;
    db::sites::set_connection_status(db, site_id, ConnectionStatus::Pending).await?;
    db::sites::get(db, site_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;
    use crate::sites::{CreateSite, create};

    fn server(host: &str, port: u16, user: &str) -> ServerDetails {
        ServerDetails {
            host: host.into(),
            port,
            user: user.into(),
            key_id: None,
        }
    }

    fn shown(fingerprint: &str) -> ServerKey {
        ServerKey {
            key_type: "ssh-ed25519".into(),
            fingerprint: fingerprint.into(),
        }
    }

    async fn new_site(db: &Db, mode: ConnectionMode) -> Site {
        let input = CreateSite {
            name: "Shop".into(),
            url: "https://shop.example".into(),
            connection_mode: mode,
            tags: vec![],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        };
        create(db, input).await.expect("site")
    }

    #[test]
    fn classifies_a_server_key_as_new_trusted_or_changed() {
        let new = compare(shown("SHA256:a"), None);
        assert_eq!(
            (new.status, &new.trusted_fingerprint),
            (HostKeyStatus::New, &None)
        );

        let trusted = compare(shown("SHA256:a"), Some("SHA256:a".into()));
        assert_eq!(
            (trusted.status, &trusted.trusted_fingerprint),
            (HostKeyStatus::Trusted, &None)
        );

        let changed = compare(shown("SHA256:b"), Some("SHA256:a".into()));
        assert_eq!(changed.status, HostKeyStatus::Changed);
        assert_eq!(
            (
                changed.fingerprint.as_str(),
                changed.trusted_fingerprint.as_deref()
            ),
            ("SHA256:b", Some("SHA256:a"))
        );
    }

    #[tokio::test]
    async fn saving_the_server_creates_the_app_key_and_cleans_the_input() {
        let (db, secrets, pool) = (
            Db::in_memory().await.expect("db"),
            MemoryStore::default(),
            SshPool::default(),
        );
        let site = new_site(&db, ConnectionMode::Ssh).await;

        let saved = save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server(" SSH.Shop.example ", 2222, "shopuser"),
        )
        .await
        .expect("save");
        assert_eq!(
            (
                saved.ssh_host.as_deref(),
                saved.ssh_port,
                saved.ssh_user.as_deref()
            ),
            (Some("ssh.shop.example"), 2222, Some("shopuser"))
        );
        let key = public_key(&db, &secrets, &site.id).await.expect("key");
        assert_eq!(
            (saved.ssh_key_id.as_deref(), key.label.as_str()),
            (Some(key.id.as_str()), keys::APP_KEY_LABEL)
        );
        assert!(
            secrets.get(&key.keyring_ref).expect("get").is_some(),
            "the private half is in the keychain"
        );

        // Saving again reuses the same key.
        let again = save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server("ssh.shop.example", 2222, "shopuser"),
        )
        .await
        .expect("save again");
        assert_eq!(again.ssh_key_id, saved.ssh_key_id);
        assert_eq!(db::ssh_keys::list(&db).await.expect("keys").len(), 1);
    }

    #[tokio::test]
    async fn changing_the_server_forgets_what_was_found_on_the_old_one() {
        let (db, secrets, pool) = (
            Db::in_memory().await.expect("db"),
            MemoryStore::default(),
            SshPool::default(),
        );
        let site = new_site(&db, ConnectionMode::Ssh).await;
        save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server("old.example", 22, "fleet"),
        )
        .await
        .expect("save");
        db::sites::set_ssh_wordpress(&db, &site.id, Some("~/public_html"), Some("wp"))
            .await
            .expect("wordpress");
        db::sites::set_connection_status(&db, &site.id, ConnectionStatus::Connected)
            .await
            .expect("status");

        let same = save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server("old.example", 22, "fleet"),
        )
        .await
        .expect("same server");
        assert_eq!(
            (same.wp_path.as_deref(), same.connection_status),
            (Some("~/public_html"), ConnectionStatus::Connected)
        );

        let moved = save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server("new.example", 22, "fleet"),
        )
        .await
        .expect("new server");
        assert_eq!(
            (moved.wp_path, moved.wp_cli_cmd, moved.connection_status),
            (None, None, ConnectionStatus::Pending)
        );
    }

    #[tokio::test]
    async fn rejects_bad_server_details_and_plugin_sites() {
        let (db, secrets, pool) = (
            Db::in_memory().await.expect("db"),
            MemoryStore::default(),
            SshPool::default(),
        );
        let site = new_site(&db, ConnectionMode::Ssh).await;
        let cases = [
            ("", "fleet", "invalid_ssh_host"),
            ("ssh://x.example", "fleet", "invalid_ssh_host"),
            ("x.example", "", "invalid_ssh_user"),
            ("x.example", "root; id", "invalid_ssh_user"),
        ];
        for (host, user, expected) in cases {
            let error = save_server(&db, &secrets, &pool, &site.id, &server(host, 22, user))
                .await
                .expect_err(expected);
            assert_eq!(error.code(), expected);
        }
        assert_eq!(
            save_server(
                &db,
                &secrets,
                &pool,
                &site.id,
                &server("x.example", 0, "fleet")
            )
            .await
            .expect_err("port")
            .code(),
            "invalid_ssh_port"
        );
        assert_eq!(
            scan_host(&db, &site.id)
                .await
                .expect_err("no server saved")
                .code(),
            "ssh_not_configured"
        );

        db::sites::set_connection_mode(&db, &site.id, ConnectionMode::Connector)
            .await
            .expect("switch");
        let error = save_server(
            &db,
            &secrets,
            &pool,
            &site.id,
            &server("x.example", 22, "fleet"),
        )
        .await
        .expect_err("plugin site");
        assert_eq!(error.code(), "not_supported");
    }
}
