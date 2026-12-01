//! Phase 8 safety, against the dev/ docker sites, in both modes. The model is played by the
//! test, calling tools as Claude would, so the result does not depend on a model's answers.

use std::sync::Arc;

use serde_json::json;

use super::changes;
use super::tools::{Phase, ToolHost};
use crate::db::ai::{self as ai_db, ChangeStatus, SessionKind};
use crate::db::sites::Site;
use crate::health::HttpHealth;
use crate::runner::live_tests::{PLUGIN, SSH, connect_plugin, connect_ssh, wait_for_status, wp};
use crate::secrets::MemoryStore;
use crate::state::AppState;

/// A must-use plugin, so the change runs on every page load.
const FILE: &str = "wp-content/mu-plugins/fp-ai-test.php";
const GOOD: &str = "<?php\n// FleetPress AI test file.\n$fp_ai_test = 'one';\n";

/// Removes the test file with a plain shell command: WP-CLI cannot run while it breaks the site.
fn remove_test_file(docker: (&str, &str, &str)) {
    let status = std::process::Command::new("docker")
        .current_dir(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .args([
            "compose",
            "-f",
            "dev/docker-compose.yml",
            "exec",
            "-T",
            "-u",
            "root",
            docker.0,
        ])
        .args([
            "rm",
            "-f",
            "/var/www/html/wp-content/mu-plugins/fp-ai-test.php",
        ])
        .status()
        .expect("docker");
    assert!(status.success());
}

fn host(state: &AppState, session_id: &str, site: &Site, phase: Phase) -> ToolHost {
    ToolHost::new(
        state.clone(),
        Arc::new(HttpHealth::default()),
        session_id,
        site.clone(),
        SessionKind::Speed,
        phase,
    )
}

async fn check_one_mode(state: &AppState, site: &Site, docker: (&str, &str, &str)) {
    let label = docker.0;
    let session = ai_db::create_session(&state.db, &site.id, SessionKind::Speed, "anthropicApi")
        .await
        .expect("session");

    // Audit: read, then propose. Nothing can change yet.
    let audit = host(state, &session.id, site, Phase::Audit);
    let read = audit.call("read_file", &json!({ "path": FILE })).await;
    assert!(
        !read.is_error && read.text.contains("$fp_ai_test"),
        "{label}: {read:?}"
    );
    let refused = audit
        .call("read_file", &json!({ "path": "wp-config.php" }))
        .await;
    assert!(
        refused.is_error && refused.text.contains("ai_path_refused"),
        "{label}: {refused:?}"
    );
    let plan = json!({
        "summary": "Change a test value.",
        "steps": [{ "id": "s1", "title": "Change the value", "tool": "edit_file", "target": FILE, "risk": "low", "why": "test" }]
    });
    let proposed = audit.call("propose_plan", &plan).await;
    assert!(!proposed.is_error, "{label}: {proposed:?}");
    let sneaky = audit
        .call(
            "edit_file",
            &json!({ "step_id": "s1", "path": FILE, "search": "'one'", "replace": "'two'" }),
        )
        .await;
    assert!(sneaky.is_error, "{label}: no write tools while auditing");

    // Apply before the user approved: refused by gate 1, file untouched.
    let apply = host(state, &session.id, site, Phase::Apply);
    let early = apply
        .call(
            "edit_file",
            &json!({ "step_id": "s1", "path": FILE, "search": "'one'", "replace": "'two'" }),
        )
        .await;
    assert!(early.text.contains("ai_not_approved"), "{label}: {early:?}");
    assert!(
        wp(
            docker,
            &[
                "eval",
                "echo file_get_contents( WPMU_PLUGIN_DIR . '/fp-ai-test.php' );",
                "--skip-plugins"
            ]
        )
        .contains("'one'")
    );

    // The user approves; the edit is backed up, made, and the site still loads.
    assert!(
        ai_db::approve_plan(&state.db, &session.id)
            .await
            .expect("approve")
    );
    let edited = apply
        .call(
            "edit_file",
            &json!({ "step_id": "s1", "path": FILE, "search": "'one'", "replace": "'two'" }),
        )
        .await;
    assert!(!edited.is_error, "{label}: {edited:?}");
    let change = ai_db::list_changes(&state.db, &session.id)
        .await
        .expect("changes")[0]
        .clone();
    assert_eq!(change.status, ChangeStatus::Applied);
    assert!(change.backup_id.is_some(), "{label}: backed up first");
    assert!(
        wp(
            docker,
            &[
                "eval",
                "echo file_get_contents( WPMU_PLUGIN_DIR . '/fp-ai-test.php' );",
                "--skip-plugins"
            ]
        )
        .contains("'two'")
    );

    // Undo puts the file back.
    let undone = changes::undo(state, &change.id).await.expect("undo");
    assert_eq!(undone.status, ChangeStatus::Undone);
    assert!(
        wp(
            docker,
            &[
                "eval",
                "echo file_get_contents( WPMU_PLUGIN_DIR . '/fp-ai-test.php' );",
                "--skip-plugins"
            ]
        )
        .contains("'one'")
    );

    // A change that passes the syntax check but breaks every page is put back at once,
    // and the session stops.
    let session = ai_db::create_session(&state.db, &site.id, SessionKind::Speed, "anthropicApi")
        .await
        .expect("session");
    let audit = host(state, &session.id, site, Phase::Audit);
    assert!(!audit.call("propose_plan", &plan).await.is_error);
    assert!(
        ai_db::approve_plan(&state.db, &session.id)
            .await
            .expect("approve")
    );
    let apply = host(state, &session.id, site, Phase::Apply);
    let broken = apply
        .call(
            "edit_file",
            &json!({ "step_id": "s1", "path": FILE, "search": "$fp_ai_test = 'one';", "replace": "fp_ai_test_missing_function();" }),
        )
        .await;
    assert!(
        broken.is_error && broken.text.contains("put the file back"),
        "{label}: {broken:?}"
    );
    assert!(apply.stopped().await);
    let change = ai_db::list_changes(&state.db, &session.id)
        .await
        .expect("changes")[0]
        .clone();
    assert_eq!(change.status, ChangeStatus::AutoRestored, "{label}");
    wait_for_status(docker, 200).await;
    let after = apply.call("read_file", &json!({ "path": FILE })).await;
    assert!(
        after.is_error,
        "{label}: nothing more runs after a broken change"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn approved_edits_are_backed_up_undoable_and_a_breaking_edit_is_put_back_in_both_modes() {
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    for docker in [SSH, PLUGIN] {
        remove_test_file(docker);
    }
    for docker in [SSH, PLUGIN] {
        // A single-quoted PHP literal, so `$fp_ai_test` is written as is.
        let literal = format!("'{}'", GOOD.replace('\\', "\\\\").replace('\'', "\\'"));
        wp(
            docker,
            &[
                "eval",
                &format!(
                    "@mkdir( WPMU_PLUGIN_DIR ); file_put_contents( WPMU_PLUGIN_DIR . '/fp-ai-test.php', {literal} );"
                ),
                "--skip-plugins",
            ],
        );
    }
    wp(
        PLUGIN,
        &[
            "option",
            "update",
            "fleetpress_connector_file_access",
            "1",
            "--skip-plugins",
        ],
    );

    let ssh = connect_ssh(&state).await;
    check_one_mode(&state, &ssh, SSH).await;
    let plugin = connect_plugin(&state).await;
    check_one_mode(&state, &plugin, PLUGIN).await;

    wp(
        PLUGIN,
        &[
            "option",
            "update",
            "fleetpress_connector_file_access",
            "0",
            "--skip-plugins",
        ],
    );
    for docker in [SSH, PLUGIN] {
        remove_test_file(docker);
    }
    crate::transport::ssh::wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
}

struct Collected(std::sync::Mutex<Vec<String>>);

impl super::session::AiEvents for Collected {
    fn message(&self, message: &crate::db::ai::AiMessage) {
        if let Ok(mut seen) = self.0.lock() {
            seen.push(format!("{:?}", message.kind));
        }
    }
    fn session(&self, _session: &crate::db::ai::AiSession) {}
}

/// 8.1 + 8.3: a real Claude Code CLI session (the user's own login) starts the sidecar,
/// whose tool call reaches the local tool API and comes back with the site's data.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites, a signed-in claude CLI, and spends a few tokens"]
async fn the_claude_cli_reaches_fleetpress_tools_through_the_sidecar() {
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    // The app looks for the sidecar next to its own binary; in tests that is deps/.
    let built = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(
            std::fs::read_dir(
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"),
            )
            .expect("binaries/")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .find(|name| name.to_string_lossy().starts_with("fleetpress-mcp-"))
            .expect("a built sidecar"),
        );
    let target = std::env::current_exe()
        .expect("exe")
        .parent()
        .expect("dir")
        .join("fleetpress-mcp");
    std::fs::copy(&built, &target).expect("run `node scripts/build-sidecar.mjs --dev` first");

    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let site = connect_ssh(&state).await;
    let events = Arc::new(Collected(std::sync::Mutex::new(Vec::new())));
    let session = super::session::start(
        &state,
        events.clone(),
        &site.id,
        SessionKind::Ask,
        Some("Which WordPress version does this site run? Use the site_info tool, then answer in one sentence.".into()),
    )
    .await
    .expect("start");

    let mut finished = None;
    for _ in 0..180 {
        let now = ai_db::get_session(&state.db, &session.id)
            .await
            .expect("get");
        if !matches!(now.status, crate::db::ai::SessionStatus::Running) {
            finished = Some(now);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    let finished = finished.expect("the session finished within 3 minutes");
    let messages = ai_db::list_messages(&state.db, &session.id)
        .await
        .expect("messages");
    let call = messages
        .iter()
        .find(|message| message.kind == crate::db::ai::MessageKind::ToolResult)
        .expect("a tool call reached FleetPress");
    assert_eq!(call.content["name"], "site_info");
    assert_eq!(call.content["ok"], true, "{call:?}");
    assert!(
        messages
            .iter()
            .any(|message| message.kind == crate::db::ai::MessageKind::Text),
        "Claude answered: {messages:?}"
    );
    assert_eq!(
        finished.status,
        crate::db::ai::SessionStatus::Finished,
        "{:?}",
        finished.error
    );
    let _ = std::fs::remove_file(&target);
    crate::transport::ssh::wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &site.id,
    )
    .await
    .expect("remove key");
}
