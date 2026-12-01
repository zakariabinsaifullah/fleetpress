//! "Export diagnostics": one text file a user can send for support. It holds the app
//! version, a few counts, and the recent app log. Everything passes through the redactor
//! first, so no key, password, pairing code or signature can end up in it.

use std::path::{Path, PathBuf};

use crate::db::sites::ConnectionStatus;
use crate::db::{self, Db};
use crate::error::AppResult;
use crate::logging::redact;
use crate::settings;
use crate::transport::ConnectionMode;

/// How much of the log goes into the file: the newest lines of the newest files.
const LOG_FILES: usize = 3;
const LOG_LINES: usize = 3000;

/// What the file says about the app, without naming any site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFacts {
    pub version: String,
    pub created_at: String,
    pub settings: String,
    pub sites: String,
    pub runs: String,
}

/// The file's text. Pure, so it can be tested with made-up logs.
pub fn build(facts: &AppFacts, log: &str) -> String {
    let report = format!(
        "FleetPress diagnostics\n\
         Created: {}\n\
         App version: {}\n\
         System: {} ({})\n\
         Settings: {}\n\
         Sites: {}\n\
         Recent runs: {}\n\
         \n\
         This file holds the app's own log. Passwords, keys, pairing codes and signatures \
         are removed. Site addresses and server names can appear in it.\n\
         \n\
         ---- App log (newest last) ----\n\
         {}\n",
        facts.created_at,
        facts.version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        facts.settings,
        facts.sites,
        facts.runs,
        log.trim_end(),
    );
    // The log was redacted when it was written. Do it again: an older log file, or a
    // header line, must not be the one place a secret slips through.
    redact(&report)
}

/// The newest lines of the newest log files in `dir`, oldest first.
pub fn recent_log(dir: &Path) -> String {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("fleetpress") && name.ends_with(".log")
                        })
                })
                .collect()
        })
        .unwrap_or_default();
    // Daily files are named by date, so name order is time order.
    files.sort();
    let newest = &files[files.len().saturating_sub(LOG_FILES)..];
    let text: String = newest
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
}

/// Counts and settings for the header. Names and addresses of sites are left out.
pub async fn facts(db: &Db, version: &str) -> AppResult<AppFacts> {
    let settings = settings::load(db).await?;
    let sites = db::sites::list(db).await?;
    let count =
        |test: &dyn Fn(&db::sites::Site) -> bool| sites.iter().filter(|site| test(site)).count();
    let runs = db::runs::list(db, 20).await?;
    let mut statuses: Vec<String> = runs
        .iter()
        .map(|run| format!("{:?} {:?}", run.kind, run.status).to_lowercase())
        .collect();
    statuses.dedup();
    Ok(AppFacts {
        version: version.to_owned(),
        created_at: crate::clock::now(),
        settings: format!(
            "language {:?}, core updates {:?}, backups kept {}",
            settings.language, settings.core_update_policy, settings.backup_retention
        )
        .to_lowercase(),
        sites: format!(
            "{} in total, {} SSH, {} plugin, {} connected, {} with a connection problem, {} needing attention",
            sites.len(),
            count(&|site| site.connection_mode == ConnectionMode::Ssh),
            count(&|site| site.connection_mode == ConnectionMode::Connector),
            count(&|site| site.connection_status == ConnectionStatus::Connected),
            count(&|site| site.connection_status == ConnectionStatus::Error),
            count(&|site| site.needs_attention.is_some()),
        ),
        runs: if runs.is_empty() {
            "none".to_owned()
        } else {
            format!("{} (newest first: {})", runs.len(), statuses.join(", "))
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> AppFacts {
        AppFacts {
            version: "0.1.0".into(),
            created_at: "2026-12-01T10:00:00.000Z".into(),
            settings: "language en".into(),
            sites: "2 in total".into(),
            runs: "none".into(),
        }
    }

    #[test]
    fn the_file_contains_no_key_password_pairing_code_or_signature() {
        let signature = "q8Zt3kXvN2mB7wR1yL5pD9fH4jC6sA0eG2uI8oP3tY7rE1wQ5zX9vB4nM6kJ2hF0dS8aL3gT7cV1xN5bW9eR2yU4iO==";
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\nQyNTUxOQAAACDw\n-----END OPENSSH PRIVATE KEY-----";
        let log = format!(
            "2026-12-01 INFO pairing with pairing code: K7M2Q9XD\n\
             2026-12-01 WARN ssh login failed password=hunter2-secret\n\
             2026-12-01 INFO request X-FleetPress-Signature: {signature}\n\
             2026-12-01 INFO header Authorization: Bearer abc123def456\n\
             2026-12-01 ERROR imported key {key}\n\
             2026-12-01 INFO {{\"api_key\": \"sk-ant-api03-abcdefghijklmnop\"}}\n\
             2026-12-01 INFO connector signing key {signature}\n\
             2026-12-01 INFO the run finished"
        );
        let file = build(&facts(), &log);
        for secret in [
            "K7M2Q9XD",
            "hunter2-secret",
            signature,
            "abc123def456",
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ",
            "sk-ant-api03",
            "QyNTUxOQ",
        ] {
            assert!(!file.contains(secret), "{secret} leaked into:\n{file}");
        }
        assert!(file.contains("the run finished"), "ordinary lines stay");
        assert!(file.contains("App version: 0.1.0") && file.contains("Sites: 2 in total"));
    }

    #[test]
    fn only_the_newest_lines_of_the_newest_files_are_included() {
        let dir = std::env::temp_dir().join(format!("fleetpress-diag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        for day in 1..=5 {
            std::fs::write(
                dir.join(format!("fleetpress.2026-11-0{day}.log")),
                format!("day {day}\n"),
            )
            .expect("write");
        }
        std::fs::write(dir.join("other.txt"), "not a log\n").expect("write");
        assert_eq!(recent_log(&dir), "day 3\nday 4\nday 5");
        std::fs::write(
            dir.join("fleetpress.2026-11-06.log"),
            "x\n".repeat(LOG_LINES + 10),
        )
        .expect("write");
        let log = recent_log(&dir);
        assert_eq!(log.lines().count(), LOG_LINES);
        assert!(!log.contains("day"));
        std::fs::remove_dir_all(&dir).expect("clean up");
        assert_eq!(recent_log(&dir), "", "a missing folder gives an empty log");
    }
}
