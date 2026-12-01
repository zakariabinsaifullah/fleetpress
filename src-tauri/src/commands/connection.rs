//! Commands for connecting to a site and using the connection.

use crate::sites::busy;
use tauri::State;

use crate::db::sites::Site;
use crate::db::ssh_keys::SshKey;
use crate::error::AppResult;
use crate::sites::backups::{self, BackupList};
use crate::sites::connect;
use crate::state::AppState;
use crate::transport::ssh::discover::WpCandidate;
use crate::transport::ssh::keys;
use crate::transport::ssh::wizard::{self, HostKeyScan, ServerDetails};
use crate::transport::ssh::wpcli::ServerInfo;
use crate::transport::types::ConnectionReport;

/// The public key to add to the hosting account for this site.
#[tauri::command]
pub async fn ssh_public_key(state: State<'_, AppState>, id: String) -> AppResult<SshKey> {
    wizard::public_key(&state.db, state.secrets.as_ref(), &id).await
}

/// Imports a private key the user already has. The passphrase is used once and not stored.
#[tauri::command]
pub async fn ssh_import_key(
    state: State<'_, AppState>,
    label: String,
    key_text: String,
    passphrase: Option<String>,
) -> AppResult<SshKey> {
    let label = crate::sites::validate::name(&label)?;
    keys::import(
        &state.db,
        state.secrets.as_ref(),
        &label,
        &key_text,
        passphrase.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn ssh_save_server(
    state: State<'_, AppState>,
    id: String,
    server: ServerDetails,
) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        wizard::save_server(&state.db, state.secrets.as_ref(), &state.ssh, &id, &server).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_scan_host(state: State<'_, AppState>, id: String) -> AppResult<HostKeyScan> {
    wizard::scan_host(&state.db, &id).await
}

#[tauri::command]
pub async fn ssh_trust_host(
    state: State<'_, AppState>,
    id: String,
    fingerprint: String,
    replace_changed: bool,
) -> AppResult<HostKeyScan> {
    busy::while_locked(&state.db, &id, || async {
        wizard::trust_host(&state.db, &state.ssh, &id, &fingerprint, replace_changed).await
    })
    .await
}

/// Uses the SSH password once to add the key. The password is not stored or logged.
#[tauri::command]
pub async fn ssh_install_key(
    state: State<'_, AppState>,
    id: String,
    password: String,
) -> AppResult<()> {
    busy::while_locked(&state.db, &id, || async {
        wizard::install_key_with_password(&state.db, state.secrets.as_ref(), &id, &password).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_check_server(state: State<'_, AppState>, id: String) -> AppResult<ServerInfo> {
    busy::while_locked(&state.db, &id, || async {
        wizard::check_server(&state.db, state.secrets.as_ref(), &state.ssh, &id).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_install_wp_cli(state: State<'_, AppState>, id: String) -> AppResult<ServerInfo> {
    busy::while_locked(&state.db, &id, || async {
        wizard::install_wp_cli(&state.db, state.secrets.as_ref(), &state.ssh, &id).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_find_wordpress(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<WpCandidate>> {
    busy::while_locked(&state.db, &id, || async {
        wizard::find_wordpress(&state.db, state.secrets.as_ref(), &state.ssh, &id).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_choose_wordpress(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        wizard::choose_wordpress(&state.db, state.secrets.as_ref(), &state.ssh, &id, &path).await
    })
    .await
}

#[tauri::command]
pub async fn ssh_remove_from_server(state: State<'_, AppState>, id: String) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        wizard::remove_from_server(&state.db, state.secrets.as_ref(), &state.ssh, &id).await
    })
    .await
}

#[tauri::command]
pub async fn test_site_connection(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<ConnectionReport> {
    busy::while_locked(&state.db, &id, || async {
        connect::test(&state, &id).await
    })
    .await
}

#[tauri::command]
pub async fn refresh_site_inventory(state: State<'_, AppState>, id: String) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        connect::refresh_inventory(&state, &id).await
    })
    .await
}

/// The site's backups, checked against what is really on the site.
#[tauri::command]
pub async fn list_site_backups(state: State<'_, AppState>, id: String) -> AppResult<BackupList> {
    backups::list(&state, &id).await
}

/// Removes one backup from the site and marks its record deleted.
#[tauri::command]
pub async fn delete_site_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> AppResult<()> {
    busy::while_locked(&state.db, &id, || async {
        backups::delete(&state, &id, &backup_id).await
    })
    .await
}

/// Removes backups beyond the "backups to keep" setting. Returns how many were removed.
#[tauri::command]
pub async fn clean_site_backups(state: State<'_, AppState>, id: String) -> AppResult<usize> {
    busy::while_locked(&state.db, &id, || async {
        backups::clean(&state, &id).await
    })
    .await
}

/// Downloads a backup from the site to this computer and keeps the newest few.
#[tauri::command]
pub async fn download_site_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> AppResult<Vec<crate::sites::offsite::OffsiteCopy>> {
    busy::while_locked(&state.db, &id, || async {
        crate::sites::offsite::download(&state, &id, &backup_id).await
    })
    .await
}

/// The backup copies kept on this computer for a site.
#[tauri::command]
pub async fn list_offsite_copies(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<crate::sites::offsite::OffsiteCopy>> {
    crate::sites::offsite::list(&state, &id).await
}

/// Sends a kept copy back to the site and restores it.
#[tauri::command]
pub async fn restore_offsite_copy(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> AppResult<crate::health::HealthReport> {
    busy::while_locked(&state.db, &id, || async {
        crate::sites::offsite::restore(&state, &id, &file_name).await
    })
    .await
}
