//! Backups taken by AI sessions. The content is kept by the app (under the data folder's
//! `ai-backups/`), so an edit that takes the site down can still be put back, and each one
//! is recorded in the `backups` table with a `location` starting with `app:`.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::db::backups::{self, Backup, BackupKind, BackupStatus, NewBackup};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const LOCATION_PREFIX: &str = "app:";

/// Whether a backup record is one the app keeps itself.
pub fn is_app_backup(location: &str) -> bool {
    location.starts_with(LOCATION_PREFIX)
}

fn file_for(data_dir: &Path, location: &str) -> AppResult<PathBuf> {
    let relative = location
        .strip_prefix(LOCATION_PREFIX)
        .filter(|rest| {
            rest.starts_with("ai-backups/")
                && !rest.split('/').any(|part| part == ".." || part.is_empty())
        })
        .ok_or_else(|| AppError::Internal(format!("not an AI backup location: {location}")))?;
    Ok(data_dir.join(relative))
}

/// Keeps `content` as the backup of `target` (a file path or an `seo:` key) and records it.
pub async fn keep(
    state: &AppState,
    site_id: &str,
    session_id: &str,
    target: &str,
    content: &str,
    sha256: &str,
) -> AppResult<Backup> {
    let relative = format!("ai-backups/{session_id}/{}.bak", uuid::Uuid::now_v7());
    let file = state.data_dir.join(&relative);
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    tokio::fs::write(&file, content).await?;
    backups::insert(
        &state.db,
        &NewBackup {
            site_id: site_id.to_owned(),
            run_id: None,
            kind: BackupKind::File,
            target: target.to_owned(),
            version: None,
            location: format!("{LOCATION_PREFIX}{relative}"),
            size: i64::try_from(content.len()).ok(),
            meta: Some(json!({ "aiSession": session_id, "sha256": sha256 })),
        },
    )
    .await
}

/// The content an AI backup holds.
pub async fn content(state: &AppState, backup: &Backup) -> AppResult<String> {
    let file = file_for(&state.data_dir, &backup.location)?;
    tokio::fs::read_to_string(&file)
        .await
        .map_err(|_| AppError::NotFound(crate::error::Entity::Backup))
}

/// Removes an AI backup's content and marks its record deleted.
pub async fn delete(state: &AppState, backup: &Backup) -> AppResult<()> {
    let file = file_for(&state.data_dir, &backup.location)?;
    let _ = tokio::fs::remove_file(&file).await;
    backups::set_status(&state.db, &backup.id, BackupStatus::Deleted).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_locations_inside_the_ai_backups_folder_are_used() {
        let dir = Path::new("/data");
        assert_eq!(
            file_for(dir, "app:ai-backups/s1/x.bak").expect("ok"),
            Path::new("/data/ai-backups/s1/x.bak")
        );
        for bad in [
            "app:../etc/passwd",
            "app:ai-backups/../x",
            "ai-backups/x",
            "app:other/x",
            "app:ai-backups//x",
        ] {
            assert!(file_for(dir, bad).is_err(), "{bad}");
        }
        assert!(is_app_backup("app:ai-backups/s/x.bak"));
        assert!(!is_app_backup("/home/u/.fleetpress/backups/x.tgz"));
    }
}
