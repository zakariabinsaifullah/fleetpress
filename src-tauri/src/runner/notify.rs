//! System notifications when a run finishes or a site fails, in the user's language.

use std::sync::LazyLock;

use serde_json::{Value, json};

use super::messages::{fill, template};
use crate::db::runs::{Run, RunKind, RunSite, RunStatus};
use crate::settings::Language;

fn section(file: &str) -> Value {
    serde_json::from_str::<Value>(file)
        .map(|all| all["notifications"].clone())
        .unwrap_or(Value::Null)
}

static ENGLISH: LazyLock<Value> =
    LazyLock::new(|| section(include_str!("../../../src/i18n/en.json")));
static BANGLA: LazyLock<Value> =
    LazyLock::new(|| section(include_str!("../../../src/i18n/bn.json")));

/// One notification text, falling back to English, then to the key.
fn text(language: Language, key: &str, params: &Value) -> String {
    let own = match language {
        Language::En => &*ENGLISH,
        Language::Bn => &*BANGLA,
    };
    template(own, key, params)
        .or_else(|| template(&ENGLISH, key, params))
        .map(|found| fill(found, params))
        .unwrap_or_else(|| key.to_owned())
}

/// What a notification says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// The notification for a finished run.
pub fn run_finished(language: Language, run: &Run) -> Notice {
    let number = |name: &str| {
        run.summary
            .as_ref()
            .and_then(|summary| summary.get(name))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let title = if run.status == RunStatus::Stopped {
        "runStopped"
    } else if run.kind == RunKind::Check {
        "checkFinished"
    } else {
        "updateFinished"
    };
    let mut parts = Vec::new();
    if run.kind == RunKind::Update {
        for name in ["updated", "rolledBack"] {
            let count = number(name);
            if count > 0 {
                parts.push(text(language, name, &json!({ "count": count })));
            }
        }
    }
    let failed = number("failed");
    if failed > 0 {
        parts.push(text(language, "problems", &json!({ "count": failed })));
    } else if run.status != RunStatus::Stopped {
        parts.push(text(
            language,
            "allFine",
            &json!({ "count": number("sites") }),
        ));
    }
    Notice {
        title: text(language, title, &json!({})),
        body: parts.join(" "),
    }
}

/// The notification for one site that failed during a run.
pub fn site_failed(language: Language, site: &RunSite) -> Notice {
    Notice {
        title: text(
            language,
            "siteFailedTitle",
            &json!({ "name": site.site_name }),
        ),
        body: text(language, "siteFailedBody", &json!({})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(kind: RunKind, status: RunStatus, summary: Value) -> Run {
        Run {
            id: "run".into(),
            kind,
            status,
            options: json!({}),
            created_at: String::new(),
            started_at: None,
            finished_at: None,
            summary: Some(summary),
        }
    }

    #[test]
    fn says_what_a_run_did_in_both_languages() {
        let update = run(
            RunKind::Update,
            RunStatus::Partial,
            json!({ "sites": 3, "updated": 5, "rolledBack": 1, "failed": 1 }),
        );
        assert_eq!(
            run_finished(Language::En, &update),
            Notice {
                title: "Update finished".into(),
                body: "5 updates installed. 1 update was undone because it broke a site. 1 site needs your attention.".into()
            }
        );
        let check = run(
            RunKind::Check,
            RunStatus::Succeeded,
            json!({ "sites": 1, "failed": 0 }),
        );
        assert_eq!(
            run_finished(Language::En, &check).body,
            "1 site checked. It looks fine."
        );
        let stopped = run(
            RunKind::Update,
            RunStatus::Stopped,
            json!({ "sites": 2, "updated": 1 }),
        );
        assert_eq!(
            run_finished(Language::En, &stopped),
            Notice {
                title: "Stopped".into(),
                body: "1 update installed.".into()
            }
        );

        for notice in [
            run_finished(Language::Bn, &update),
            run_finished(Language::Bn, &check),
            run_finished(Language::Bn, &stopped),
        ] {
            assert!(
                !notice.title.is_empty() && !notice.title.is_ascii(),
                "Bangla title: {notice:?}"
            );
            assert!(
                !notice.body.contains("{{") && !notice.body.contains("allFine"),
                "{notice:?}"
            );
        }
    }

    #[test]
    fn names_the_site_that_failed() {
        let site = RunSite {
            run_id: "run".into(),
            site_id: "site".into(),
            site_name: "Flower Shop".into(),
            position: 0,
            status: RunStatus::Failed,
            current_step: None,
            started_at: None,
            finished_at: None,
            error: None,
            before_health: None,
            after_health: None,
            changes: None,
        };
        assert_eq!(
            site_failed(Language::En, &site).title,
            "Flower Shop needs attention"
        );
        assert!(
            site_failed(Language::Bn, &site)
                .title
                .starts_with("Flower Shop")
        );
    }
}
