//! One change to a site at a time.
//!
//! A run locks each site it works on. Manual changes (deleting a site, switching or
//! re-setting up its connection, restoring a backup, switching a plugin off, removing
//! backups) take the same lock for as long as they run, so they never land in the middle
//! of an update, and a run never starts in the middle of one of them.

use std::future::Future;

use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};

fn busy() -> AppError {
    AppError::Conflict {
        code: code::SITE_BUSY,
        message: "FleetPress is working on this site right now. Try again when that has finished."
            .into(),
    }
}

/// Runs `work` while holding the site's lock. Refuses at once if a run (or another
/// manual change) holds it. The lock is released whatever `work` returns.
pub async fn while_locked<T, F, Fut>(db: &Db, site_id: &str, work: F) -> AppResult<T>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = AppResult<T>>,
{
    // Fails with "not found" for a site that does not exist, before trying to lock it.
    db::sites::get(db, site_id).await?;
    let owner = format!("manual-{}", uuid::Uuid::now_v7());
    if !db::sites::try_lock(db, site_id, &owner).await? {
        return Err(busy());
    }
    let outcome = work().await;
    // Deleting the site removes its row, and with it the lock: nothing to release then.
    if let Err(error) = db::sites::unlock(db, site_id, &owner).await {
        tracing::warn!(
            code = error.code(),
            "could not release a site lock after a manual change"
        );
    }
    outcome
}

/// Whether a run or a manual change is working on the site now.
pub async fn is_busy(db: &Db, site_id: &str) -> AppResult<bool> {
    Ok(db::sites::get(db, site_id)
        .await?
        .locked_by_run_id
        .is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{CreateSite, create};
    use crate::transport::ConnectionMode;

    async fn site(db: &Db) -> String {
        let input = CreateSite {
            name: "Shop".into(),
            url: "https://shop.example".into(),
            connection_mode: ConnectionMode::Ssh,
            tags: vec![],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        };
        create(db, input).await.expect("site").id
    }

    #[tokio::test]
    async fn a_manual_change_is_refused_while_a_run_holds_the_site() {
        let db = Db::in_memory().await.expect("db");
        let id = site(&db).await;
        assert!(db::sites::try_lock(&db, &id, "run-1").await.expect("lock"));

        let refused = while_locked(&db, &id, || async { Ok(()) })
            .await
            .expect_err("busy");
        assert_eq!(refused.code(), code::SITE_BUSY);
        assert!(is_busy(&db, &id).await.expect("busy"));
        assert_eq!(
            db::sites::get(&db, &id)
                .await
                .expect("site")
                .locked_by_run_id
                .as_deref(),
            Some("run-1"),
            "the run's lock is left alone"
        );
    }

    #[tokio::test]
    async fn the_lock_is_held_during_the_change_and_released_after_it_even_on_error() {
        let db = Db::in_memory().await.expect("db");
        let id = site(&db).await;
        let db2 = db.clone();
        let id2 = id.clone();
        let seen = while_locked(&db, &id, || async move {
            // A run trying to start now cannot take the site.
            db::sites::try_lock(&db2, &id2, "run-1").await
        })
        .await
        .expect("change");
        assert!(!seen, "a run cannot lock the site during a manual change");
        assert!(
            !is_busy(&db, &id).await.expect("free"),
            "released afterwards"
        );

        let failed: AppResult<()> = while_locked(&db, &id, || async {
            Err(AppError::Internal("boom".into()))
        })
        .await;
        assert!(failed.is_err());
        assert!(
            !is_busy(&db, &id).await.expect("free"),
            "released after an error too"
        );
        assert_eq!(
            while_locked(&db, "missing", || async { Ok(()) })
                .await
                .expect_err("missing")
                .code(),
            "site_not_found"
        );
    }
}
