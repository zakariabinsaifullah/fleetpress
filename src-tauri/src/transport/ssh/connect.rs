//! Opening SSH connections for saved sites, and keeping them open between commands.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::Mutex;

use super::client::{SshAuth, SshSession, SshTarget};
use super::command::RemotePath;
use super::errors;
use super::keys;
use super::site::{SshSite, WpCli};
use crate::db::sites::Site;
use crate::db::{self, Db};
use crate::error::AppResult;
use crate::secrets::SecretStore;

/// Where to log in for a site. Fails as `ssh_not_configured` until the server details are saved.
pub fn target_of(site: &Site) -> AppResult<SshTarget> {
    match (&site.ssh_host, &site.ssh_user) {
        (Some(host), Some(user)) if !host.is_empty() && !user.is_empty() => Ok(SshTarget {
            host: host.clone(),
            port: site.ssh_port,
            user: user.clone(),
        }),
        _ => Err(errors::not_configured()),
    }
}

/// The fingerprint the user chose to trust for this site's server, if any.
pub async fn trusted_fingerprint(db: &Db, target: &SshTarget) -> AppResult<Option<String>> {
    Ok(db::known_hosts::find(db, &target.host, target.port)
        .await?
        .map(|known| known.fingerprint))
}

/// Opens a new connection with the site's key. The server must already be trusted.
pub async fn open_session(
    db: &Db,
    secrets: &dyn SecretStore,
    site: &Site,
) -> AppResult<SshSession> {
    let target = target_of(site)?;
    let key_id = site
        .ssh_key_id
        .as_deref()
        .ok_or_else(errors::not_configured)?;
    let key = keys::load_private(db, secrets, key_id).await?;
    let trusted = trusted_fingerprint(db, &target).await?;
    SshSession::connect(&target, &SshAuth::Key(key), trusted.as_deref()).await
}

/// A site's open connection, if any, behind its own lock.
type Slot = Arc<Mutex<Option<Arc<SshSession>>>>;

/// Open connections, one per site, reused between commands.
#[derive(Default)]
pub struct SshPool {
    /// One slot per site. The map's lock is held only to find a slot; opening a
    /// connection holds that site's slot alone, so a slow server never holds up others.
    sessions: Mutex<HashMap<String, Slot>>,
}

impl SshPool {
    async fn slot(&self, site_id: &str) -> Slot {
        Arc::clone(
            self.sessions
                .lock()
                .await
                .entry(site_id.to_owned())
                .or_default(),
        )
    }

    /// The site's open connection, or a new one if there is none or it has dropped.
    pub async fn session(
        &self,
        db: &Db,
        secrets: &dyn SecretStore,
        site: &Site,
    ) -> AppResult<Arc<SshSession>> {
        let slot = self.slot(&site.id).await;
        let mut current = slot.lock().await;
        if let Some(existing) = current.as_ref()
            && !existing.is_closed()
        {
            return Ok(Arc::clone(existing));
        }
        let session = Arc::new(open_session(db, secrets, site).await?);
        *current = Some(Arc::clone(&session));
        Ok(session)
    }

    /// Closes and forgets a site's connection, for example after its details change.
    pub async fn forget(&self, site_id: &str) {
        let slot = self.sessions.lock().await.remove(site_id);
        if let Some(slot) = slot
            && let Some(session) = slot.lock().await.take()
        {
            session.close().await;
        }
    }

    /// A ready-to-use connection to the site's WordPress.
    pub async fn site(
        &self,
        db: &Db,
        secrets: &dyn SecretStore,
        site: &Site,
    ) -> AppResult<SshSite> {
        let wp_path = site
            .wp_path
            .as_deref()
            .ok_or_else(errors::not_configured)
            .and_then(RemotePath::parse)?;
        let wp_cli = site
            .wp_cli_cmd
            .as_deref()
            .and_then(WpCli::parse)
            .ok_or_else(errors::not_configured)?;
        let allow_root = site.ssh_user.as_deref() == Some("root");
        let session = self.session(db, secrets, site).await?;
        Ok(SshSite::new(session, &site.id, wp_path, wp_cli, allow_root))
    }
}
