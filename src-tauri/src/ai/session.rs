//! Running AI sessions: one at a time, in phases.
//!
//! A Speed or SEO session first **audits** (read-only tools plus `propose_plan`) and then
//! waits. Only after the user approves the plan does an **apply** phase run, with write
//! tools behind the four gates and the site locked like a run. An Ask session only reads.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::local_api::{LocalApi, ToolBackend};
use super::stream::{AiEvent, parse_line};
use super::tools::{Phase, ToolHost, ToolOutput, specs};
use super::{api, cli, prompts};
use crate::db::ai::{self as ai_db, AiMessage, AiSession, MessageKind, SessionKind, SessionStatus};
use crate::db::sites::Site;
use crate::error::{AppError, AppResult, code};
use crate::health::{HealthChecker, HttpHealth};
use crate::settings::{self, AiProvider};
use crate::state::AppState;

/// Most model turns in one phase.
const MAX_TURNS: usize = 40;

/// Where live updates go (the window, in the app).
pub trait AiEvents: Send + Sync {
    fn message(&self, message: &AiMessage);
    fn session(&self, session: &AiSession);
}

struct Active {
    session_id: String,
    stop: Arc<AtomicBool>,
}

/// The session that is running, if any.
#[derive(Default)]
pub struct AiSessions {
    active: Mutex<Option<Active>>,
}

impl AiSessions {
    fn claim(&self, session_id: &str) -> AppResult<Arc<AtomicBool>> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if active.is_some() {
            return Err(AppError::Conflict {
                code: code::AI_SESSION_ACTIVE,
                message: "An AI session is already working. Wait for it or stop it first.".into(),
            });
        }
        let stop = Arc::new(AtomicBool::new(false));
        *active = Some(Active {
            session_id: session_id.to_owned(),
            stop: Arc::clone(&stop),
        });
        Ok(stop)
    }

    fn release(&self) {
        *self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Asks the running session to stop. An edit in progress finishes first.
    pub fn stop(&self, session_id: &str) -> bool {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match active.as_ref() {
            Some(active) if active.session_id == session_id => {
                active.stop.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }
}

/// Context shared by everything one phase does.
struct PhaseRun {
    state: AppState,
    events: Arc<dyn AiEvents>,
    session_id: String,
    host: Arc<ToolHost>,
    stop: Arc<AtomicBool>,
}

impl PhaseRun {
    async fn note(&self, kind: MessageKind, content: Value) {
        match ai_db::add_message(&self.state.db, &self.session_id, kind, &content).await {
            Ok(message) => self.events.message(&message),
            Err(error) => tracing::warn!(code = error.code(), "could not store an AI message"),
        }
    }

    async fn tool(&self, name: &str, input: &Value) -> ToolOutput {
        let output = self.host.call(name, input).await;
        let shown: String = output.text.chars().take(4000).collect();
        self.note(
            MessageKind::ToolResult,
            json!({ "name": name, "ok": !output.is_error, "text": shown }),
        )
        .await;
        output
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

/// The local API hands each sidecar call to the phase, which records it.
struct Backend(Arc<PhaseRun>, Vec<Value>);

#[async_trait]
impl ToolBackend for Backend {
    fn list(&self) -> Value {
        Value::Array(self.1.clone())
    }

    async fn call(&self, name: &str, input: &Value) -> ToolOutput {
        if self.0.stopping() {
            return ToolOutput {
                text: "The user stopped the session. Do nothing more.".into(),
                is_error: true,
            };
        }
        self.0.tool(name, input).await
    }
}

/// Whether AI can run: which provider, and what it needs.
pub async fn ready(state: &AppState) -> AppResult<AiProvider> {
    let current = settings::load(&state.db).await?;
    let ok = match current.ai_provider {
        AiProvider::ClaudeCli => cli::find().await.is_some() && sidecar_path().is_some(),
        AiProvider::AnthropicApi => current.has_anthropic_key,
    };
    if ok {
        Ok(current.ai_provider)
    } else {
        Err(AppError::Validation {
            code: code::AI_NOT_READY,
            message: "AI is not set up yet. Open Settings → AI.".into(),
        })
    }
}

/// The MCP sidecar, bundled next to the app's own binary.
pub fn sidecar_path() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "fleetpress-mcp.exe"
    } else {
        "fleetpress-mcp"
    };
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    path.is_file().then_some(path)
}

fn provider_name(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::ClaudeCli => "claudeCli",
        AiProvider::AnthropicApi => "anthropicApi",
    }
}

/// Starts a Speed, SEO or Ask session on a site. Returns at once; work continues in the background.
pub async fn start(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    site_id: &str,
    kind: SessionKind,
    question: Option<String>,
) -> AppResult<AiSession> {
    let provider = ready(state).await?;
    let site = crate::db::sites::get(&state.db, site_id).await?;
    let session = ai_db::create_session(&state.db, site_id, kind, provider_name(provider)).await?;
    let prompt = match kind {
        SessionKind::Speed => "Check this site's speed and propose fixes.".to_owned(),
        SessionKind::Seo => {
            "Check this site's SEO titles and descriptions and propose filling the gaps.".to_owned()
        }
        SessionKind::Ask => question.unwrap_or_default(),
    };
    let phase = if kind == SessionKind::Ask {
        Phase::Ask
    } else {
        Phase::Audit
    };
    spawn_phase(state, events, &session, site, phase, prompt)?;
    Ok(session)
}

/// The user approved the plan: run the apply phase.
pub async fn approve(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session_id: &str,
) -> AppResult<AiSession> {
    let session = ai_db::get_session(&state.db, session_id).await?;
    if !ai_db::approve_plan(&state.db, session_id).await? {
        return Err(AppError::Conflict {
            code: code::AI_NOT_APPROVED,
            message: "There is no plan waiting for approval.".into(),
        });
    }
    let site = crate::db::sites::get(&state.db, &session.site_id).await?;
    let plan = session.plan.clone().unwrap_or(Value::Null);
    let prompt = format!(
        "The user approved this plan. Carry it out now.\n{}",
        serde_json::to_string_pretty(&plan).unwrap_or_default()
    );
    let session = ai_db::get_session(&state.db, session_id).await?;
    events.session(&session);
    spawn_phase(state, events, &session, site, Phase::Apply, prompt)?;
    Ok(session)
}

/// The user said no to the plan.
pub async fn decline(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session_id: &str,
) -> AppResult<AiSession> {
    ai_db::set_status(&state.db, session_id, SessionStatus::Stopped, None).await?;
    let session = ai_db::get_session(&state.db, session_id).await?;
    events.session(&session);
    Ok(session)
}

/// Another question in an Ask session. Earlier answers are included for context.
pub async fn ask(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session_id: &str,
    question: String,
) -> AppResult<AiSession> {
    let session = ai_db::get_session(&state.db, session_id).await?;
    if session.kind != SessionKind::Ask {
        return Err(AppError::Conflict {
            code: code::AI_NOT_APPROVED,
            message: "Questions can only be asked in an Ask session.".into(),
        });
    }
    let history: Vec<String> = ai_db::list_messages(&state.db, session_id)
        .await?
        .into_iter()
        .filter_map(|message| match message.kind {
            MessageKind::User => Some(format!("User: {}", message.content["text"].as_str()?)),
            MessageKind::Text => Some(format!("You: {}", message.content["text"].as_str()?)),
            _ => None,
        })
        .collect();
    let earlier = history
        .iter()
        .rev()
        .take(12)
        .rev()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n\n");
    let prompt = format!("Earlier in this conversation:\n{earlier}\n\nNew question: {question}");
    let site = crate::db::sites::get(&state.db, &session.site_id).await?;
    ai_db::set_status(&state.db, session_id, SessionStatus::Running, None).await?;
    // Stored as the user's words only, not the whole prompt.
    let session = ai_db::get_session(&state.db, session_id).await?;
    spawn_phase_with(
        state,
        events,
        &session,
        site,
        Phase::Ask,
        prompt,
        Some(question),
    )?;
    Ok(session)
}

fn spawn_phase(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session: &AiSession,
    site: Site,
    phase: Phase,
    prompt: String,
) -> AppResult<()> {
    let shown = prompt.clone();
    spawn_phase_with(state, events, session, site, phase, prompt, Some(shown))
}

fn spawn_phase_with(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session: &AiSession,
    site: Site,
    phase: Phase,
    prompt: String,
    shown: Option<String>,
) -> AppResult<()> {
    let stop = state.ai.claim(&session.id)?;
    let state = state.clone();
    let session = session.clone();
    tokio::spawn(async move {
        let worker = {
            let state = state.clone();
            let events = Arc::clone(&events);
            let session = session.clone();
            tokio::spawn(async move {
                run_phase(&state, events, &session, site, phase, prompt, shown, stop).await
            })
        };
        let outcome = match worker.await {
            Ok(outcome) => outcome,
            Err(panic) => Err(AppError::Internal(format!(
                "the AI session crashed: {panic}"
            ))),
        };
        if let Err(error) = outcome {
            tracing::warn!(code = error.code(), detail = ?error, "an AI session failed");
            let _ = ai_db::set_status(
                &state.db,
                &session.id,
                SessionStatus::Failed,
                Some(&error.to_string()),
            )
            .await;
        }
        state.ai.release();
        if let Ok(session) = ai_db::get_session(&state.db, &session.id).await {
            events.session(&session);
        }
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_phase(
    state: &AppState,
    events: Arc<dyn AiEvents>,
    session: &AiSession,
    site: Site,
    phase: Phase,
    prompt: String,
    shown: Option<String>,
    stop: Arc<AtomicBool>,
) -> AppResult<()> {
    let health: Arc<dyn HealthChecker> = Arc::new(HttpHealth::default());
    let host = Arc::new(ToolHost::new(
        state.clone(),
        health,
        &session.id,
        site.clone(),
        session.kind,
        phase,
    ));
    let run = Arc::new(PhaseRun {
        state: state.clone(),
        events: Arc::clone(&events),
        session_id: session.id.clone(),
        host: Arc::clone(&host),
        stop,
    });
    if let Some(text) = shown {
        run.note(MessageKind::User, json!({ "text": text })).await;
    }

    // Changing the site takes the same lock as an update run.
    let lock_owner = format!("ai-{}", session.id);
    if phase == Phase::Apply
        && !crate::db::sites::try_lock(&state.db, &site.id, &lock_owner).await?
    {
        return Err(AppError::Conflict {
            code: code::SITE_BUSY,
            message:
                "A check or update is working on this site. Approve again when it has finished."
                    .into(),
        });
    }
    let system = prompts::system(&site, session.kind, phase);
    let provider = settings::load(&state.db).await?.ai_provider;
    let outcome = match provider {
        AiProvider::AnthropicApi => run_api(&run, &system, &prompt).await,
        AiProvider::ClaudeCli => run_cli(&run, &system, &prompt).await,
    };
    if phase == Phase::Apply {
        let _ = crate::db::sites::unlock(&state.db, &site.id, &lock_owner).await;
    }
    outcome?;

    let (status, error) = if host.stopped().await {
        (
            SessionStatus::Failed,
            Some("A change made the site stop loading. FleetPress put it back and stopped."),
        )
    } else if run.stopping() {
        (SessionStatus::Stopped, None)
    } else if phase == Phase::Audit && host.plan_proposed().await {
        (SessionStatus::WaitingApproval, None)
    } else {
        (SessionStatus::Finished, None)
    };
    ai_db::set_status(&state.db, &session.id, status, error).await?;
    Ok(())
}

/// The API provider: a tool-use loop over the Messages API.
async fn run_api(run: &Arc<PhaseRun>, system: &str, prompt: &str) -> AppResult<()> {
    let current = settings::load(&run.state.db).await?;
    let key = settings::anthropic_key(&run.state.db, run.state.secrets.as_ref())
        .await?
        .ok_or_else(|| AppError::Validation {
            code: code::AI_NOT_READY,
            message: "Add an Anthropic API key in Settings → AI.".into(),
        })?;
    let session = ai_db::get_session(&run.state.db, &run.session_id).await?;
    let tools: Vec<Value> = specs(run.host.phase(), session.kind)
        .iter()
        .map(|spec| api::tool(spec.name, spec.description, &spec.schema))
        .collect();
    let mut messages = vec![json!({ "role": "user", "content": prompt })];
    for _ in 0..MAX_TURNS {
        if run.stopping() || run.host.stopped().await {
            break;
        }
        let response = api::send(
            &key,
            &api::request_body(&current.ai_model, system, &tools, &messages),
        )
        .await?;
        for text in api::texts(&response) {
            run.note(MessageKind::Text, json!({ "text": text })).await;
        }
        if response["stop_reason"] == "refusal" {
            return Err(AppError::Site {
                code: code::AI_PROVIDER_FAILED,
                message: "Claude declined this request.".into(),
                hint: Some("Try a different request."),
                detail: response.get("stop_details").map(Value::to_string),
            });
        }
        // The whole content goes back unchanged (thinking blocks included).
        messages.push(json!({ "role": "assistant", "content": response["content"] }));
        let calls = api::tool_uses(&response);
        if calls.is_empty() {
            break;
        }
        let mut results = Vec::new();
        for (id, name, input) in calls {
            run.note(
                MessageKind::ToolCall,
                json!({ "name": name, "input": input }),
            )
            .await;
            let output = run.tool(&name, &input).await;
            results.push(json!({
                "type": "tool_result",
                "tool_use_id": id,
                "content": output.text,
                "is_error": output.is_error,
            }));
        }
        messages.push(json!({ "role": "user", "content": results }));
        let done = match run.host.phase() {
            Phase::Audit => run.host.plan_proposed().await,
            Phase::Apply => run.host.report().await.is_some(),
            Phase::Ask => false,
        };
        if done {
            break;
        }
    }
    Ok(())
}

/// The CLI provider: `claude -p` with FleetPress's MCP sidecar as its only tools.
async fn run_cli(run: &Arc<PhaseRun>, system: &str, prompt: &str) -> AppResult<()> {
    let not_ready = |message: &str| AppError::Validation {
        code: code::AI_NOT_READY,
        message: message.to_owned(),
    };
    let binary = cli::find()
        .await
        .ok_or_else(|| not_ready("Claude Code was not found on this computer."))?;
    let sidecar = sidecar_path()
        .ok_or_else(|| not_ready("FleetPress's AI helper is missing from this install."))?;
    let session = ai_db::get_session(&run.state.db, &run.session_id).await?;
    let tool_specs = specs(run.host.phase(), session.kind);
    let listed: Vec<Value> = tool_specs
        .iter()
        .map(|spec| json!({ "name": spec.name, "description": spec.description, "inputSchema": spec.schema }))
        .collect();
    let names: Vec<&str> = tool_specs.iter().map(|spec| spec.name).collect();
    let api = LocalApi::start(Arc::new(Backend(Arc::clone(run), listed))).await?;

    // The MCP config holds this session's token: private file, removed afterwards.
    let folder = run.state.data_dir.join("tmp");
    tokio::fs::create_dir_all(&folder).await?;
    let config = folder.join(format!("mcp-{}.json", uuid::Uuid::now_v7()));
    let body = json!({ "mcpServers": { super::stream::MCP_SERVER: {
        "command": sidecar.display().to_string(),
        "env": { "FLEETPRESS_TOOL_PORT": api.port.to_string(), "FLEETPRESS_TOOL_TOKEN": api.token },
    } } });
    write_private(&config, &body.to_string()).await?;

    let result = drive_cli(run, &binary, &config, &names, system, prompt).await;
    let _ = tokio::fs::remove_file(&config).await;
    api.stop();
    result
}

async fn write_private(path: &std::path::Path, text: &str) -> AppResult<()> {
    tokio::fs::write(path, text).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).await?;
    }
    Ok(())
}

async fn drive_cli(
    run: &Arc<PhaseRun>,
    binary: &std::path::Path,
    config: &std::path::Path,
    tools: &[&str],
    system: &str,
    prompt: &str,
) -> AppResult<()> {
    let mut child = cli::command(binary)
        .args(cli::args(config, tools, system))
        .current_dir(run.state.data_dir.join("tmp"))
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(prompt.as_bytes()).await?;
        drop(stdin);
    }
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Internal("no output from claude".into()))?;
    let mut lines = BufReader::new(stdout).lines();
    let mut failure: Option<String> = None;
    loop {
        if run.stopping() || run.host.stopped().await {
            let _ = child.kill().await;
            break;
        }
        let line = tokio::select! {
            line = lines.next_line() => line?,
            () = tokio::time::sleep(std::time::Duration::from_millis(500)) => continue,
        };
        let Some(line) = line else { break };
        for event in parse_line(&line) {
            match event {
                AiEvent::Text { text } => {
                    run.note(MessageKind::Text, json!({ "text": text })).await
                }
                AiEvent::ToolCall { name, input, .. } => {
                    run.note(
                        MessageKind::ToolCall,
                        json!({ "name": name, "input": input }),
                    )
                    .await;
                }
                AiEvent::Finished {
                    ok: false, error, ..
                } => failure = error,
                _ => {}
            }
        }
    }
    let status = child.wait().await?;
    let broke_site = run.host.stopped().await;
    if let Some(error) = failure.filter(|_| !run.stopping() && !broke_site) {
        return Err(AppError::Site {
            code: code::AI_PROVIDER_FAILED,
            message: "Claude Code stopped with an error.".into(),
            hint: Some(
                "Check that Claude Code is signed in (run `claude` in a terminal), then try again.",
            ),
            detail: Some(format!("{error} (exit {status})")),
        });
    }
    Ok(())
}
