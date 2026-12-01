//! Copies of site backups kept on this computer (Phase 10.10), so a backup survives even
//! if the site or its server is lost. Stored under the data folder's `offsite/<site id>/`;
//! the newest N per site are kept (N = the "backups to keep" setting).

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::connect;
use crate::ai::backups::is_app_backup;
use crate::db::backups::{self, BackupStatus};
use crate::db::{self};
use crate::error::{AppError, AppResult, Entity};
use crate::health::HealthReport;
use crate::settings;
use crate::state::AppState;
use crate::transport::types::BackupRef;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OffsiteCopy {
    pub file_name: String,
    pub size: u64,
    /// Seconds since 1970, when the copy was saved.
    pub saved_at: u64,
}

fn folder(state: &AppState, site_id: &str) -> PathBuf {
    state.data_dir.join("offsite").join(site_id)
}

/// A backup's file name, only if it is a plain name (no folders, nothing hidden).
pub fn safe_name(location: &str) -> Option<&str> {
    (!location.is_empty()
        && !location.starts_with('.')
        && location.len() <= 255
        && !location.contains(['/', '\\', ':'])
        && !location.chars().any(char::is_control))
    .then_some(location)
}

/// The copies beyond the newest `keep`, oldest last in the input order (newest first).
pub fn beyond(copies: &[OffsiteCopy], keep: usize) -> Vec<OffsiteCopy> {
    copies.iter().skip(keep.max(1)).cloned().collect()
}

/// The site's copies, newest first.
pub async fn list(state: &AppState, site_id: &str) -> AppResult<Vec<OffsiteCopy>> {
    let dir = folder(state, site_id);
    let mut copies = Vec::new();
    let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
        return Ok(copies);
    };
    while let Some(entry) = entries.next_entry().await? {
        let metadata = entry.metadata().await?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !metadata.is_file() || safe_name(&name).is_none() {
            continue;
        }
        let saved_at = metadata
            .modified()
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_secs());
        copies.push(OffsiteCopy {
            file_name: name,
            size: metadata.len(),
            saved_at,
        });
    }
    copies.sort_by(|a, b| {
        b.saved_at
            .cmp(&a.saved_at)
            .then(b.file_name.cmp(&a.file_name))
    });
    Ok(copies)
}

fn reference(record: &backups::Backup) -> BackupRef {
    BackupRef {
        kind: record.kind,
        target: record.target.clone(),
        version: record.version.clone(),
        location: record.location.clone(),
        size: record.size,
    }
}

async fn write_new(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let partial = path.with_extension("partial");
    tokio::fs::write(&partial, bytes).await?;
    tokio::fs::rename(&partial, path).await?;
    Ok(())
}

/// Downloads one of the site's backups to this computer and keeps the newest N.
pub async fn download(
    state: &AppState,
    site_id: &str,
    backup_id: &str,
) -> AppResult<Vec<OffsiteCopy>> {
    let record = backups::get(&state.db, backup_id).await?;
    if record.site_id != site_id
        || is_app_backup(&record.location)
        || matches!(record.status, BackupStatus::Deleted | BackupStatus::Missing)
    {
        return Err(AppError::NotFound(Entity::Backup));
    }
    let name = safe_name(&record.location).ok_or(AppError::NotFound(Entity::Backup))?;
    let site = db::sites::get(&state.db, site_id).await?;
    let bytes = connect::open(state, &site)
        .await?
        .download_backup(&reference(&record))
        .await?;
    write_new(&folder(state, site_id).join(name), &bytes).await?;

    let keep = settings::load(&state.db).await?.backup_retention as usize;
    for old in beyond(&list(state, site_id).await?, keep) {
        let _ = tokio::fs::remove_file(folder(state, site_id).join(&old.file_name)).await;
    }
    list(state, site_id).await
}

/// Sends a kept copy back to the site and restores it, as from the Backups tab.
pub async fn restore(state: &AppState, site_id: &str, file_name: &str) -> AppResult<HealthReport> {
    let name = safe_name(file_name).ok_or(AppError::NotFound(Entity::Backup))?;
    let record = backups::list_for_site(&state.db, site_id)
        .await?
        .into_iter()
        .find(|record| record.location == name)
        .ok_or(AppError::NotFound(Entity::Backup))?;
    let bytes = tokio::fs::read(folder(state, site_id).join(name))
        .await
        .map_err(|_| AppError::NotFound(Entity::Backup))?;
    let site = db::sites::get(&state.db, site_id).await?;
    connect::open(state, &site)
        .await?
        .upload_backup(&reference(&record), &bytes)
        .await?;
    backups::set_status(&state.db, &record.id, BackupStatus::Available).await?;
    crate::runner::service::restore_backup(state, site_id, &record.id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_backup_names_are_used_as_files() {
        assert_eq!(
            safe_name("plugin@akismet@5.5@2026.tgz"),
            Some("plugin@akismet@5.5@2026.tgz")
        );
        for bad in ["", "../x", "a/b", ".partial-x", "c:x", "a\\b", "a\nb"] {
            assert_eq!(safe_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn keeps_the_newest_copies() {
        let copy = |name: &str, at: u64| OffsiteCopy {
            file_name: name.into(),
            size: 1,
            saved_at: at,
        };
        let copies = [copy("c", 3), copy("b", 2), copy("a", 1)];
        assert_eq!(beyond(&copies, 2), [copy("a", 1)]);
        assert!(beyond(&copies, 5).is_empty());
        assert_eq!(beyond(&copies, 0).len(), 2, "at least one is always kept");
    }
}
