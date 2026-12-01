//! Undoing what an AI session changed: put the backed-up content back on the site.

use crate::ai::gates::SeoTarget;
use crate::ai::{backups as ai_backups, paths};
use crate::db::ai::{self, AiChange, ChangeStatus};
use crate::db::backups::{self, Backup, BackupStatus};
use crate::error::{AppError, AppResult, Entity};
use crate::state::AppState;
use crate::transport::SiteConnection;

/// Writes an AI backup back to the site: a file's old content, or an SEO field's old value.
pub async fn put_back(
    state: &AppState,
    connection: &dyn SiteConnection,
    backup: &Backup,
) -> AppResult<()> {
    let old = ai_backups::content(state, backup).await?;
    if backup.target.starts_with("seo:") {
        let target = SeoTarget::parse(&backup.target)?;
        connection
            .seo_write(target.post_id, target.field, &old)
            .await?;
    } else {
        let path = paths::check(&backup.target)?;
        let now = connection.read_file(&path).await?;
        if now.content != old {
            connection.write_file(&path, &old, &now.sha256).await?;
        }
    }
    backups::set_status(&state.db, &backup.id, BackupStatus::Restored).await
}

/// The user's Undo on one change in the AI changes list.
pub async fn undo(state: &AppState, change_id: &str) -> AppResult<AiChange> {
    let change = ai::get_change(&state.db, change_id).await?;
    if change.status != ChangeStatus::Applied {
        return Ok(change);
    }
    let backup_id = change
        .backup_id
        .as_deref()
        .ok_or(AppError::NotFound(Entity::Backup))?;
    let backup = backups::get(&state.db, backup_id).await?;
    let site = crate::db::sites::get(&state.db, &change.site_id).await?;
    let connection = crate::sites::connect::open(state, &site).await?;
    put_back(state, connection.as_ref(), &backup).await?;
    ai::mark_change(&state.db, &change.id, ChangeStatus::Undone).await?;
    ai::get_change(&state.db, &change.id).await
}
