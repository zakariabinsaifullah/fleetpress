//! Development builds only: connects the two docker test sites from `dev/` at startup, so
//! screens can be tried by hand without clicking through both connect wizards each time.
//!
//! ```text
//! FLEETPRESS_DATA_DIR=/some/scratch/folder FLEETPRESS_DEV_SEED=1 \
//! FLEETPRESS_DEV_SSH_PASSWORD=... FLEETPRESS_DEV_PAIRING_CODE=... pnpm tauri dev
//! ```
//!
//! It only runs with a custom data folder that has no sites yet, and uses the same
//! functions as the wizards. Nothing here is compiled into release builds.

use crate::db;
use crate::error::AppResult;
use crate::sites::{self, CreateSite, connect};
use crate::state::AppState;
use crate::transport::ConnectionMode;
use crate::transport::connector::pair;
use crate::transport::ssh::wizard::{self, ServerDetails};

fn site(name: &str, url: &str, mode: ConnectionMode, tag: &str) -> CreateSite {
    CreateSite {
        name: name.into(),
        url: url.into(),
        connection_mode: mode,
        tags: vec![tag.into()],
        notes: String::new(),
        ssh_host: None,
        ssh_port: None,
        ssh_user: None,
        wp_path: None,
    }
}

async fn seed(state: &AppState) -> AppResult<()> {
    let (db, secrets, pool) = (&state.db, state.secrets.as_ref(), state.ssh.as_ref());
    if let Ok(password) = std::env::var("FLEETPRESS_DEV_SSH_PASSWORD") {
        let created = sites::create(
            db,
            site(
                "Dev SSH site",
                "http://localhost:8081",
                ConnectionMode::Ssh,
                "dev",
            ),
        )
        .await?;
        let id = created.id.as_str();
        let server = ServerDetails {
            host: "localhost".into(),
            port: 2222,
            user: "fleet".into(),
            key_id: None,
        };
        wizard::save_server(db, secrets, pool, id, &server).await?;
        let scan = wizard::scan_host(db, id).await?;
        wizard::trust_host(db, pool, id, &scan.fingerprint, false).await?;
        wizard::install_key_with_password(db, secrets, id, &password).await?;
        wizard::check_server(db, secrets, pool, id).await?;
        wizard::choose_wordpress(db, secrets, pool, id, "/var/www/html").await?;
        connect::test(state, id).await?;
        connect::refresh_inventory(state, id).await?;
    }
    if let Ok(code) = std::env::var("FLEETPRESS_DEV_PAIRING_CODE") {
        let created = sites::create(
            db,
            site(
                "Dev plugin site",
                "http://localhost:8082",
                ConnectionMode::Connector,
                "dev",
            ),
        )
        .await?;
        pair::pair(db, secrets, &created.id, &code).await?;
        connect::test(state, &created.id).await?;
        connect::refresh_inventory(state, &created.id).await?;
    }
    Ok(())
}

/// Seeds the docker sites if asked to, and only into an empty, custom data folder.
pub async fn run_if_asked(state: &AppState) {
    let asked = std::env::var_os("FLEETPRESS_DEV_SEED").is_some()
        && std::env::var_os("FLEETPRESS_DATA_DIR").is_some();
    if !asked || !matches!(db::sites::list(&state.db).await, Ok(existing) if existing.is_empty()) {
        return;
    }
    match seed(state).await {
        Ok(()) => tracing::info!("connected the dev docker sites"),
        Err(error) => {
            tracing::warn!(code = error.code(), detail = ?error, "could not connect the dev docker sites")
        }
    }
}
