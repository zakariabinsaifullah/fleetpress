//! Using a site's connection, whichever mode it is: test it, read its updates, manage its
//! backups. Everything here goes through the `SiteConnection` trait.

use serde_json::json;

use crate::db::backups::BackupStatus;
use crate::db::sites::{ConnectionStatus, Site};
use crate::db::{self};
use crate::error::{AppError, AppResult, code};
use crate::settings;
use crate::state::AppState;
use crate::transport::types::{BackupRef, ConnectionReport};
use crate::transport::{ConnectionMode, SiteConnection, connector, ssh};

/// Opens the right kind of connection for a site.
pub async fn open(state: &AppState, site: &Site) -> AppResult<Box<dyn SiteConnection>> {
    match site.connection_mode {
        ConnectionMode::Ssh => Ok(Box::new(
            state
                .ssh
                .site(&state.db, state.secrets.as_ref(), site)
                .await?,
        )),
        ConnectionMode::Connector => {
            let client = connector::pair::client_for(state.secrets.as_ref(), site)?;
            // What the site reported at its last test; conservative until then.
            let capabilities = site
                .capabilities
                .clone()
                .and_then(|stored| serde_json::from_value(stored).ok())
                .unwrap_or(connector::connection::BASE_CAPABILITIES);
            Ok(Box::new(connector::connection::ConnectorConnection::new(
                client,
                capabilities,
            )))
        }
    }
}

/// "Test connection": checks the site and records the result on it.
pub async fn test(state: &AppState, site_id: &str) -> AppResult<ConnectionReport> {
    let site = db::sites::get(&state.db, site_id).await?;
    let outcome = match open(state, &site).await {
        Ok(connection) => connection.test().await,
        Err(error) => Err(error),
    };
    match outcome {
        Ok(report) if report.multisite => {
            db::sites::set_connection_status(&state.db, site_id, ConnectionStatus::Error).await?;
            Err(ssh::errors::multisite())
        }
        Ok(report) => {
            let capabilities =
                serde_json::to_value(report.capabilities).unwrap_or_else(|_| json!({}));
            db::sites::record_connected(
                &state.db,
                site_id,
                &report.wp_version,
                &report.php_version,
                &capabilities,
            )
            .await?;
            if let Some(version) = &report.connector_version {
                db::sites::set_connector_version(&state.db, site_id, version).await?;
            }
            Ok(report)
        }
        Err(error) => {
            // A site that was never set up stays "not connected yet" rather than "problem".
            let never_set_up = matches!(
                error.code(),
                code::SSH_NOT_CONFIGURED | code::CONNECTOR_NOT_PAIRED
            );
            if !never_set_up {
                db::sites::set_connection_status(&state.db, site_id, ConnectionStatus::Error)
                    .await?;
                if ssh::errors::is_connection_lost(&error) {
                    state.ssh.forget(site_id).await;
                }
            }
            Err(error)
        }
    }
}

/// Reads what is installed and what can be updated, and stores it on the site.
pub async fn refresh_inventory(state: &AppState, site_id: &str) -> AppResult<Site> {
    let site = db::sites::get(&state.db, site_id).await?;
    let inventory = open(state, &site).await?.inventory().await?;
    let stored =
        serde_json::to_value(&inventory).map_err(|error| AppError::Internal(error.to_string()))?;
    db::sites::record_inventory(
        &state.db,
        site_id,
        &stored,
        inventory.updates_count(),
        &inventory.core.version,
    )
    .await?;
    db::sites::get(&state.db, site_id).await
}

pub async fn list_backups(state: &AppState, site_id: &str) -> AppResult<Vec<BackupRef>> {
    let site = db::sites::get(&state.db, site_id).await?;
    open(state, &site).await?.list_backups().await
}

/// Marks the database record of a backup, if there is one, after its file was removed.
async fn mark_deleted(state: &AppState, site_id: &str, backup: &BackupRef) -> AppResult<()> {
    for record in db::backups::list_for_site(&state.db, site_id).await? {
        if record.location == backup.location && record.status == BackupStatus::Available {
            db::backups::set_status(&state.db, &record.id, BackupStatus::Deleted).await?;
        }
    }
    Ok(())
}

pub async fn delete_backup(state: &AppState, site_id: &str, backup: &BackupRef) -> AppResult<()> {
    let site = db::sites::get(&state.db, site_id).await?;
    open(state, &site).await?.delete_backup(backup).await?;
    mark_deleted(state, site_id, backup).await
}

/// The backups to remove so that only the newest `keep` of each plugin, theme, and so on
/// remain. `backups` must be newest first, as `list_backups` returns them.
pub fn beyond_retention(backups: &[BackupRef], keep: u32) -> Vec<BackupRef> {
    let mut seen: Vec<(crate::db::backups::BackupKind, &str, u32)> = Vec::new();
    let mut extra = Vec::new();
    for backup in backups {
        let position = seen
            .iter()
            .position(|(kind, target, _)| *kind == backup.kind && *target == backup.target);
        let count = match position {
            Some(index) => {
                seen[index].2 += 1;
                seen[index].2
            }
            None => {
                seen.push((backup.kind, backup.target.as_str(), 1));
                1
            }
        };
        if count > keep {
            extra.push(backup.clone());
        }
    }
    extra
}

/// Applies the "backups to keep" setting on the site. Returns how many were removed.
pub async fn clean_backups(state: &AppState, site_id: &str) -> AppResult<usize> {
    let keep = settings::load(&state.db).await?.backup_retention;
    let site = db::sites::get(&state.db, site_id).await?;
    let connection = open(state, &site).await?;
    let extra = beyond_retention(&connection.list_backups().await?, keep);
    for backup in &extra {
        connection.delete_backup(backup).await?;
        mark_deleted(state, site_id, backup).await?;
    }
    Ok(extra.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::backups::BackupKind;

    fn backup(kind: BackupKind, target: &str, stamp: u32) -> BackupRef {
        BackupRef {
            kind,
            target: target.into(),
            version: None,
            location: format!("{target}-{stamp}"),
            size: None,
        }
    }

    #[test]
    fn keeps_the_newest_of_each_thing_and_returns_the_rest() {
        // Newest first, as listed.
        let backups = [
            backup(BackupKind::Plugin, "akismet", 5),
            backup(BackupKind::Plugin, "hello", 4),
            backup(BackupKind::Plugin, "akismet", 3),
            backup(BackupKind::Theme, "akismet", 3),
            backup(BackupKind::Plugin, "akismet", 2),
            backup(BackupKind::Db, "", 2),
            backup(BackupKind::Plugin, "akismet", 1),
            backup(BackupKind::Db, "", 1),
        ];
        let locations = |keep| {
            beyond_retention(&backups, keep)
                .into_iter()
                .map(|backup| backup.location)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            locations(2),
            ["akismet-2", "akismet-1"],
            "a theme and a plugin with the same name are counted apart"
        );
        assert_eq!(locations(1), ["akismet-3", "akismet-2", "akismet-1", "-1"]);
        assert_eq!(locations(5), Vec::<String>::new());
    }
}
