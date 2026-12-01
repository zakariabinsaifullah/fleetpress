//! The Backups screen: what FleetPress recorded, checked against what is really on the site.

use std::collections::HashSet;

use serde::Serialize;

use crate::db::backups::{self, Backup, BackupStatus, NewBackup};
use crate::db::{self};
use crate::error::{AppError, AppResult, Entity, ErrorPayload};
use crate::runner::service::refuse_during_a_run;
use crate::sites::connect;
use crate::state::AppState;
use crate::transport::types::BackupRef;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupList {
    /// Newest first. Deleted backups are left out.
    pub backups: Vec<Backup>,
    /// Whether the site was asked which backups it has. If not, `problem` says why, and
    /// the list is what FleetPress last knew.
    pub checked: bool,
    pub problem: Option<ErrorPayload>,
}

/// What a comparison of the records with the site's own list found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Records whose status should change.
    pub changes: Vec<(String, BackupStatus)>,
    /// Backups on the site that FleetPress has no record of (made before it kept records,
    /// or by the connector on its own).
    pub unrecorded: Vec<BackupRef>,
}

/// Compares records with what the site has. A recorded backup the site no longer has is
/// `missing`; one that is back is `available` again.
pub fn reconcile(records: &[Backup], on_site: &[BackupRef]) -> Reconciled {
    let present: HashSet<&str> = on_site
        .iter()
        .map(|backup| backup.location.as_str())
        .collect();
    let recorded: HashSet<&str> = records
        .iter()
        .map(|record| record.location.as_str())
        .collect();
    let mut result = Reconciled::default();
    for record in records {
        let here = present.contains(record.location.as_str());
        match record.status {
            BackupStatus::Available | BackupStatus::Restored if !here => {
                result
                    .changes
                    .push((record.id.clone(), BackupStatus::Missing));
            }
            BackupStatus::Missing if here => result
                .changes
                .push((record.id.clone(), BackupStatus::Available)),
            _ => {}
        }
    }
    result.unrecorded = on_site
        .iter()
        .filter(|backup| !recorded.contains(backup.location.as_str()))
        .cloned()
        .collect();
    result
}

async fn shown(state: &AppState, site_id: &str) -> AppResult<Vec<Backup>> {
    Ok(backups::list_for_site(&state.db, site_id)
        .await?
        .into_iter()
        .filter(|backup| backup.status != BackupStatus::Deleted)
        .collect())
}

/// The site's backups, after asking the site which ones it really has.
pub async fn list(state: &AppState, site_id: &str) -> AppResult<BackupList> {
    let site = db::sites::get(&state.db, site_id).await?;
    let on_site = match connect::open(state, &site).await {
        Ok(connection) => connection.list_backups().await,
        Err(error) => Err(error),
    };
    let on_site = match on_site {
        Ok(on_site) => on_site,
        // An unreachable site still shows what FleetPress knows.
        Err(error) => {
            return Ok(BackupList {
                backups: shown(state, site_id).await?,
                checked: false,
                problem: Some(error.payload()),
            });
        }
    };
    // AI backups are kept by the app, not on the site: never "missing" there.
    let records: Vec<Backup> = backups::list_for_site(&state.db, site_id)
        .await?
        .into_iter()
        .filter(|record| !crate::ai::backups::is_app_backup(&record.location))
        .collect();
    let found = reconcile(&records, &on_site);
    for (id, status) in &found.changes {
        backups::set_status(&state.db, id, *status).await?;
    }
    for backup in found.unrecorded {
        backups::insert(
            &state.db,
            &NewBackup {
                site_id: site_id.to_owned(),
                run_id: None,
                kind: backup.kind,
                target: backup.target,
                version: backup.version,
                location: backup.location,
                size: backup.size,
                meta: None,
            },
        )
        .await?;
    }
    Ok(BackupList {
        backups: shown(state, site_id).await?,
        checked: true,
        problem: None,
    })
}

fn backup_ref(record: &Backup) -> BackupRef {
    BackupRef {
        kind: record.kind,
        target: record.target.clone(),
        version: record.version.clone(),
        location: record.location.clone(),
        size: record.size,
    }
}

/// Removes a backup from the site and marks its record deleted. A backup that is already
/// gone from the site only has its record marked.
pub async fn delete(state: &AppState, site_id: &str, backup_id: &str) -> AppResult<()> {
    refuse_during_a_run(state)?;
    let record = backups::get(&state.db, backup_id).await?;
    if record.site_id != site_id || record.status == BackupStatus::Deleted {
        return Err(AppError::NotFound(Entity::Backup));
    }
    if crate::ai::backups::is_app_backup(&record.location) {
        return crate::ai::backups::delete(state, &record).await;
    }
    if record.status != BackupStatus::Missing {
        let site = db::sites::get(&state.db, site_id).await?;
        connect::open(state, &site)
            .await?
            .delete_backup(&backup_ref(&record))
            .await?;
    }
    backups::set_status(&state.db, &record.id, BackupStatus::Deleted).await
}

/// Removes backups beyond the "backups to keep" setting. Not during a run.
pub async fn clean(state: &AppState, site_id: &str) -> AppResult<usize> {
    refuse_during_a_run(state)?;
    connect::clean_backups(state, site_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::backups::BackupKind;

    fn record(id: &str, location: &str, status: BackupStatus) -> Backup {
        Backup {
            id: id.into(),
            site_id: "site".into(),
            run_id: None,
            kind: BackupKind::Plugin,
            target: "akismet".into(),
            version: Some("5.5".into()),
            location: location.into(),
            size: None,
            status,
            created_at: "2026-12-01T00:00:00.000Z".into(),
            meta: None,
        }
    }

    fn on_site(location: &str) -> BackupRef {
        BackupRef {
            kind: BackupKind::Plugin,
            target: "akismet".into(),
            version: Some("5.5".into()),
            location: location.into(),
            size: Some(1),
        }
    }

    #[test]
    fn marks_what_the_site_lost_and_finds_what_it_never_recorded() {
        let records = [
            record("kept", "a.zip", BackupStatus::Available),
            record("gone", "b.zip", BackupStatus::Available),
            record("restored-gone", "c.zip", BackupStatus::Restored),
            record("back", "d.zip", BackupStatus::Missing),
            record("deleted", "e.zip", BackupStatus::Deleted),
        ];
        let found = reconcile(
            &records,
            &[on_site("a.zip"), on_site("d.zip"), on_site("new.zip")],
        );
        assert_eq!(
            found.changes,
            [
                ("gone".to_owned(), BackupStatus::Missing),
                ("restored-gone".to_owned(), BackupStatus::Missing),
                ("back".to_owned(), BackupStatus::Available),
            ]
        );
        assert_eq!(
            found.unrecorded,
            [on_site("new.zip")],
            "a deleted record is not brought back, an unknown file is added"
        );
        assert_eq!(
            reconcile(&records[..1], &[on_site("a.zip")]),
            Reconciled::default()
        );
    }
}
