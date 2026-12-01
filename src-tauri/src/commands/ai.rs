//! Commands for the AI features (Phase 8). Thin: checks, then `ai::session`.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::ai::cli::{self, CliStatus};
use crate::ai::session::{self, AiEvents};
use crate::db::ai::{self as ai_db, AiChange, AiMessage, AiSession, SessionKind};
use crate::error::{AppError, AppResult, code};
use crate::settings::{self, AiProvider, Settings};
use crate::state::AppState;

struct WindowAiEvents(AppHandle);

impl AiEvents for WindowAiEvents {
    fn message(&self, message: &AiMessage) {
        let _ = self.0.emit("ai:message", message);
    }
    fn session(&self, session: &AiSession) {
        let _ = self.0.emit("ai:session", session);
    }
}

fn events(app: &AppHandle) -> Arc<dyn AiEvents> {
    Arc::new(WindowAiEvents(app.clone()))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    pub provider: AiProvider,
    pub cli: CliStatus,
    pub helper_found: bool,
    pub has_api_key: bool,
    pub model: String,
}

/// What the AI settings screen shows. `check_sign_in` makes one tiny request with the CLI.
#[tauri::command]
pub async fn ai_status(state: State<'_, AppState>, check_sign_in: bool) -> AppResult<AiStatus> {
    let current = settings::load(&state.db).await?;
    Ok(AiStatus {
        provider: current.ai_provider,
        cli: cli::status(check_sign_in).await,
        helper_found: session::sidecar_path().is_some(),
        has_api_key: current.has_anthropic_key,
        model: current.ai_model,
    })
}

/// Saves the Anthropic API key in the keychain, or removes it with `null`.
#[tauri::command]
pub async fn set_ai_api_key(
    state: State<'_, AppState>,
    key: Option<String>,
) -> AppResult<Settings> {
    settings::set_anthropic_key(&state.db, state.secrets.as_ref(), key.as_deref()).await
}

#[tauri::command]
pub async fn start_ai_session(
    app: AppHandle,
    state: State<'_, AppState>,
    site_id: String,
    kind: SessionKind,
    question: Option<String>,
) -> AppResult<AiSession> {
    let question = question.map(|text| text.trim().to_owned());
    if kind == SessionKind::Ask && question.as_deref().is_none_or(str::is_empty) {
        return Err(AppError::Validation {
            code: code::AI_QUESTION_EMPTY,
            message: "Type a question first.".into(),
        });
    }
    if question
        .as_deref()
        .is_some_and(|text| text.chars().count() > 4000)
    {
        return Err(AppError::Validation {
            code: code::AI_QUESTION_EMPTY,
            message: "Keep the question under 4,000 characters.".into(),
        });
    }
    session::start(&state, events(&app), &site_id, kind, question).await
}

/// The user's approval of the proposed plan. The only way a plan becomes approved.
#[tauri::command]
pub async fn approve_ai_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<AiSession> {
    session::approve(&state, events(&app), &session_id).await
}

#[tauri::command]
pub async fn decline_ai_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<AiSession> {
    session::decline(&state, events(&app), &session_id).await
}

#[tauri::command]
pub async fn ask_ai(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    question: String,
) -> AppResult<AiSession> {
    let question = question.trim().to_owned();
    if question.is_empty() || question.chars().count() > 4000 {
        return Err(AppError::Validation {
            code: code::AI_QUESTION_EMPTY,
            message: "Type a question of up to 4,000 characters.".into(),
        });
    }
    session::ask(&state, events(&app), &session_id, question).await
}

#[tauri::command]
pub fn stop_ai_session(state: State<'_, AppState>, session_id: String) -> bool {
    state.ai.stop(&session_id)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSessionDetail {
    pub session: AiSession,
    pub messages: Vec<AiMessage>,
    pub changes: Vec<AiChange>,
}

#[tauri::command]
pub async fn get_ai_session(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<AiSessionDetail> {
    Ok(AiSessionDetail {
        session: ai_db::get_session(&state.db, &session_id).await?,
        messages: ai_db::list_messages(&state.db, &session_id).await?,
        changes: ai_db::list_changes(&state.db, &session_id).await?,
    })
}

#[tauri::command]
pub async fn list_ai_sessions(
    state: State<'_, AppState>,
    site_id: String,
) -> AppResult<Vec<AiSession>> {
    ai_db::list_sessions(&state.db, &site_id).await
}

/// Puts back what one AI change replaced. Not while a run or AI session works on the site.
#[tauri::command]
pub async fn undo_ai_change(state: State<'_, AppState>, change_id: String) -> AppResult<AiChange> {
    let change = ai_db::get_change(&state.db, &change_id).await?;
    crate::sites::busy::while_locked(&state.db, &change.site_id, || async {
        crate::ai::changes::undo(&state, &change_id).await
    })
    .await
}
