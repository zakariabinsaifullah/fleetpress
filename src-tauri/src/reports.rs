//! Monthly client reports (Phase 10.9), built only from what FleetPress already stored:
//! no site is contacted. The app turns this data into a translated HTML file.

use serde::Serialize;

use crate::db::runs::RunStatus;
use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};
use crate::runner::{Change, Outcome};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportUpdate {
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteReport {
    pub name: String,
    pub url: String,
    pub wordpress: Option<String>,
    pub checks: u32,
    pub updates: Vec<ReportUpdate>,
    /// Updates that broke the site and were put back.
    pub rolled_back: u32,
    pub failed: u32,
    /// The last health result recorded in the month: ok, warn or fail.
    pub last_health: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientReport {
    /// The tag (client) it covers; `None` for every site.
    pub tag: Option<String>,
    /// `YYYY-MM`.
    pub month: String,
    pub sites: Vec<SiteReport>,
    pub total_updates: u32,
    pub total_rolled_back: u32,
}

/// `YYYY-MM` → the first moment of that month and of the next, as stored timestamps compare.
fn month_range(month: &str) -> AppResult<(String, String)> {
    let invalid = || AppError::Validation {
        code: code::INVALID_REPORT_MONTH,
        message: "Choose a month, such as 2026-11.".into(),
    };
    let (year, number) = month.split_once('-').ok_or_else(invalid)?;
    let year: u32 = year.parse().map_err(|_| invalid())?;
    let number: u32 = number.parse().map_err(|_| invalid())?;
    if !(2000..=2999).contains(&year) || !(1..=12).contains(&number) || month.len() != 7 {
        return Err(invalid());
    }
    let (next_year, next_month) = if number == 12 {
        (year + 1, 1)
    } else {
        (year, number + 1)
    };
    Ok((
        format!("{year:04}-{number:02}-01T00:00:00.000Z"),
        format!("{next_year:04}-{next_month:02}-01T00:00:00.000Z"),
    ))
}

/// The report for one tag (or all sites) and one month.
pub async fn monthly(db: &Db, tag: Option<&str>, month: &str) -> AppResult<ClientReport> {
    let (start, end) = month_range(month)?;
    let sites: Vec<_> = db::sites::list(db)
        .await?
        .into_iter()
        .filter(|site| {
            tag.is_none_or(|tag| site.tags.iter().any(|own| own.eq_ignore_ascii_case(tag)))
        })
        .collect();
    let mut report = ClientReport {
        tag: tag.map(str::to_owned),
        month: month.to_owned(),
        sites: Vec::new(),
        total_updates: 0,
        total_rolled_back: 0,
    };
    for site in sites {
        let rows: Vec<_> = db::runs::history_for_site(db, &site.id, 1000)
            .await?
            .into_iter()
            .filter(|row| {
                row.started_at
                    .as_deref()
                    .is_some_and(|at| at >= start.as_str() && at < end.as_str())
            })
            .collect();
        let mut entry = SiteReport {
            name: site.name.clone(),
            url: site.url.clone(),
            wordpress: site.wp_version.clone(),
            checks: 0,
            updates: Vec::new(),
            rolled_back: 0,
            failed: 0,
            last_health: None,
        };
        // Newest first: the first health found is the latest.
        for row in &rows {
            if !matches!(row.status, RunStatus::Queued | RunStatus::Running) {
                entry.checks += 1;
            }
            if entry.last_health.is_none() {
                entry.last_health = row
                    .after_health
                    .as_ref()
                    .and_then(|health| health["level"].as_str())
                    .map(str::to_owned);
            }
            let changes: Vec<Change> = row
                .changes
                .clone()
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default();
            for change in changes {
                match change.outcome {
                    Outcome::Updated => entry.updates.push(ReportUpdate {
                        name: change.name,
                        from: change.from,
                        to: change.to,
                        date: row
                            .finished_at
                            .clone()
                            .or(row.started_at.clone())
                            .unwrap_or_default(),
                    }),
                    Outcome::RolledBack => entry.rolled_back += 1,
                    Outcome::Failed => entry.failed += 1,
                    _ => {}
                }
            }
        }
        entry.updates.reverse();
        report.total_updates += u32::try_from(entry.updates.len()).unwrap_or(u32::MAX);
        report.total_rolled_back += entry.rolled_back;
        report.sites.push(entry);
    }
    report
        .sites
        .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::runs::{self, RunKind, RunTarget};
    use crate::sites::{CreateSite, create};
    use crate::transport::ConnectionMode;

    async fn site(db: &Db, name: &str, tags: &[&str]) -> String {
        let created = create(
            db,
            CreateSite {
                name: name.into(),
                url: format!("https://{}.example.com", name.to_lowercase()),
                connection_mode: ConnectionMode::Ssh,
                tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
                notes: String::new(),
                ssh_host: None,
                ssh_port: None,
                ssh_user: None,
                wp_path: None,
            },
        )
        .await
        .expect("site");
        created.id
    }

    async fn finished_run(
        db: &Db,
        site_id: &str,
        name: &str,
        at: &str,
        changes: serde_json::Value,
    ) {
        let run = runs::create(
            db,
            RunKind::Update,
            &json!({}),
            &[RunTarget {
                site_id: site_id.into(),
                site_name: name.into(),
            }],
        )
        .await
        .expect("run");
        sqlx::query(
            "UPDATE run_sites SET status = 'succeeded', started_at = ?, finished_at = ?, changes = ?,
                    after_health = '{\"level\":\"ok\"}' WHERE run_id = ?",
        )
        .bind(at)
        .bind(at)
        .bind(changes.to_string())
        .bind(&run.id)
        .execute(db.pool())
        .await
        .expect("set");
    }

    fn change(name: &str, outcome: &str) -> serde_json::Value {
        json!({ "kind": "plugin", "slug": name, "name": name, "from": "1.0", "to": "1.1", "outcome": outcome, "reason": null, "backup": null })
    }

    #[tokio::test]
    async fn counts_one_clients_sites_for_one_month_only() {
        let db = Db::in_memory().await.expect("db");
        let shop = site(&db, "Shop", &["acme"]).await;
        let blog = site(&db, "Blog", &["other"]).await;
        finished_run(
            &db,
            &shop,
            "Shop",
            "2026-11-03T10:00:00.000Z",
            json!([
                change("akismet", "updated"),
                change("breaker", "rolledBack")
            ]),
        )
        .await;
        finished_run(
            &db,
            &shop,
            "Shop",
            "2026-10-30T10:00:00.000Z",
            json!([change("old", "updated")]),
        )
        .await;
        finished_run(
            &db,
            &blog,
            "Blog",
            "2026-11-05T10:00:00.000Z",
            json!([change("x", "updated")]),
        )
        .await;

        let report = monthly(&db, Some("ACME"), "2026-11").await.expect("report");
        assert_eq!(report.sites.len(), 1);
        let shop = &report.sites[0];
        assert_eq!(shop.name, "Shop");
        assert_eq!(
            shop.updates
                .iter()
                .map(|update| update.name.as_str())
                .collect::<Vec<_>>(),
            ["akismet"]
        );
        assert_eq!((shop.rolled_back, shop.checks), (1, 1));
        assert_eq!(shop.last_health.as_deref(), Some("ok"));
        assert_eq!((report.total_updates, report.total_rolled_back), (1, 1));

        let all = monthly(&db, None, "2026-11").await.expect("all");
        assert_eq!(all.sites.len(), 2);
        assert_eq!(all.total_updates, 2);
    }

    #[test]
    fn months_are_checked() {
        assert_eq!(
            month_range("2026-12").expect("ok"),
            (
                "2026-12-01T00:00:00.000Z".into(),
                "2027-01-01T00:00:00.000Z".into()
            )
        );
        for bad in ["2026-13", "26-11", "2026/11", "", "2026-1"] {
            assert_eq!(
                month_range(bad).expect_err(bad).code(),
                "invalid_report_month"
            );
        }
    }
}
