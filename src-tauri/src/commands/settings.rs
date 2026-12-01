use tauri::State;

use crate::error::AppResult;
use crate::settings::{self, Settings, SettingsPatch};
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::load(&state.db).await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> AppResult<Settings> {
    let saved = settings::update(&state.db, &patch).await?;
    state.keep_running.store(
        saved.daily_check_time.is_some(),
        std::sync::atomic::Ordering::SeqCst,
    );
    Ok(saved)
}
