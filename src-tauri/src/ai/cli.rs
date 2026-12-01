//! The Claude Code CLI provider: the user's own installed `claude`, on their own plan.
//!
//! FleetPress never signs in for the user and never passes an API key to the CLI: the
//! child process runs without `ANTHROPIC_API_KEY`, so it uses the user's own login.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;

use super::stream::MCP_SERVER;

const CHECK_TIMEOUT: Duration = Duration::from_secs(90);

/// What the app knows about the CLI on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub path: Option<String>,
    pub version: Option<String>,
    /// `None` until checked with a tiny request.
    pub signed_in: Option<bool>,
}

/// Places the CLI is usually installed, checked when the login shell does not know it
/// (apps started from the dock do not get the shell's PATH).
pub fn candidates(home: &Path) -> Vec<PathBuf> {
    let mut list = vec![
        home.join(".claude/local/claude"),
        home.join(".local/bin/claude"),
        home.join(".npm-global/bin/claude"),
        home.join(".bun/bin/claude"),
        PathBuf::from("/opt/homebrew/bin/claude"),
        PathBuf::from("/usr/local/bin/claude"),
        PathBuf::from("/usr/bin/claude"),
        home.join("AppData/Roaming/npm/claude.cmd"),
        home.join(".local/bin/claude.exe"),
    ];
    // nvm: the newest Node version first.
    if let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("bin/claude"))
            .collect();
        versions.sort();
        versions.reverse();
        list.extend(versions);
    }
    list
}

async fn from_login_shell() -> Option<PathBuf> {
    if cfg!(windows) {
        let output = Command::new("where").arg("claude").output().await.ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        return text.lines().next().map(|line| PathBuf::from(line.trim()));
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(shell)
            .args(["-lc", "command -v claude"])
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let found = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && found.starts_with('/')).then(|| PathBuf::from(found))
}

/// Finds the `claude` binary: the login shell's answer first, then the usual places.
pub async fn find() -> Option<PathBuf> {
    if let Some(found) = from_login_shell().await.filter(|path| path.is_file()) {
        return Some(found);
    }
    let home = dirs_home()?;
    candidates(&home).into_iter().find(|path| path.is_file())
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// A command for the CLI: without the API key, and with the binary's own folder first on
/// PATH so an npm-installed CLI finds the `node` next to it.
pub fn command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command.env_remove("ANTHROPIC_API_KEY");
    if let Some(folder) = binary.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut parts = vec![folder.to_path_buf()];
        parts.extend(std::env::split_paths(&path));
        if let Ok(joined) = std::env::join_paths(parts) {
            command.env("PATH", joined);
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// The CLI arguments for one session phase. Only FleetPress's own tools are allowed; the
/// CLI's built-in tools (files, shell, web) are switched off. The prompt goes on stdin.
pub fn args(mcp_config: &Path, tools: &[&str], system_prompt: &str) -> Vec<String> {
    let allowed: Vec<String> = tools
        .iter()
        .map(|tool| format!("mcp__{MCP_SERVER}__{tool}"))
        .collect();
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--mcp-config",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect();
    args.push(mcp_config.display().to_string());
    args.extend(
        [
            "--strict-mcp-config",
            "--permission-mode",
            "dontAsk",
            "--no-session-persistence",
            "--tools",
            "",
            "--allowedTools",
        ]
        .iter()
        .map(|arg| (*arg).to_owned()),
    );
    args.push(allowed.join(","));
    args.push("--append-system-prompt".to_owned());
    args.push(system_prompt.to_owned());
    args
}

/// The version string, and whether the CLI is signed in (a tiny request with no tools).
pub async fn status(check_sign_in: bool) -> CliStatus {
    let Some(path) = find().await else {
        return CliStatus {
            path: None,
            version: None,
            signed_in: None,
        };
    };
    let version = command(&path)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .await
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|text| !text.is_empty());
    let signed_in = if check_sign_in {
        let check = command(&path)
            .args([
                "-p",
                "Reply with the single word: ok",
                "--output-format",
                "json",
                "--tools",
                "",
                "--no-session-persistence",
            ])
            .stdin(Stdio::null())
            .output();
        Some(match tokio::time::timeout(CHECK_TIMEOUT, check).await {
            Ok(Ok(output)) => serde_json::from_slice::<serde_json::Value>(&output.stdout)
                .ok()
                .is_some_and(|value| value["is_error"] == false),
            _ => false,
        })
    } else {
        None
    };
    CliStatus {
        path: Some(path.display().to_string()),
        version,
        signed_in,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fleetpress_tools_are_allowed_and_built_in_tools_are_off() {
        let args = args(
            Path::new("/tmp/mcp.json"),
            &["site_info", "read_file"],
            "Be careful.",
        );
        let at = |flag: &str| args.iter().position(|arg| arg == flag).expect(flag);
        assert_eq!(
            args[at("--allowedTools") + 1],
            "mcp__fleetpress__site_info,mcp__fleetpress__read_file"
        );
        assert_eq!(args[at("--tools") + 1], "", "no built-in tools");
        assert_eq!(args[at("--permission-mode") + 1], "dontAsk");
        assert_eq!(args[at("--output-format") + 1], "stream-json");
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        assert!(args.contains(&"--no-session-persistence".to_owned()));
        assert!(args.contains(&"--verbose".to_owned()));
        assert_eq!(args[at("--mcp-config") + 1], "/tmp/mcp.json");
    }

    #[test]
    fn the_child_never_gets_the_api_key() {
        let command = command(Path::new("/usr/local/bin/claude"));
        let removed = command
            .as_std()
            .get_envs()
            .any(|(name, value)| name == "ANTHROPIC_API_KEY" && value.is_none());
        assert!(removed);
    }

    #[test]
    fn usual_install_places_are_tried() {
        let list = candidates(Path::new("/home/u"));
        assert!(list.contains(&PathBuf::from("/home/u/.claude/local/claude")));
        assert!(list.contains(&PathBuf::from("/opt/homebrew/bin/claude")));
    }
}
