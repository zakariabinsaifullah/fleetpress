//! Health checks: does the site still load, and did it get worse?
//!
//! Checks are made from this computer over HTTP, the same way a visitor's browser would,
//! so they work identically for both connection modes. See docs/PLAN.md §1.4.

mod check;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::db::sites::Site;

pub mod cert;
pub use check::HttpHealth;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    /// Loads, but something looks different. Worth a look.
    Warn,
    /// Not loading, or showing an error.
    Fail,
}

/// Text WordPress shows when something is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Marker {
    /// "There has been a critical error"
    CriticalError,
    /// "Fatal error"
    FatalError,
    /// "Error establishing a database connection"
    DatabaseError,
    /// "Briefly unavailable for scheduled maintenance"
    Maintenance,
}

impl Marker {
    const ALL: [(Marker, &'static str); 4] = [
        (Marker::CriticalError, "There has been a critical error"),
        (Marker::FatalError, "Fatal error"),
        (
            Marker::DatabaseError,
            "Error establishing a database connection",
        ),
        (
            Marker::Maintenance,
            "Briefly unavailable for scheduled maintenance",
        ),
    ];

    /// The markers found in a page.
    pub fn find_in(body: &str) -> Vec<Marker> {
        Self::ALL
            .iter()
            .filter(|(_, text)| body.contains(text))
            .map(|(marker, _)| *marker)
            .collect()
    }
}

/// Why a request got no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Timeout,
    Unreachable,
    Tls,
}

/// What one page looked like.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageCheck {
    pub url: String,
    /// `None` when the request got no answer; see `failure`.
    pub status: Option<u16>,
    pub response_ms: u64,
    pub bytes: u64,
    pub title: Option<String>,
    /// The host the request ended on, after redirects.
    pub final_host: Option<String>,
    pub markers: Vec<Marker>,
    pub failure: Option<Failure>,
    /// Whether this page decides the site's health on its own. The login page does not:
    /// many sites hide or move it, so it only counts when it gets worse.
    pub required: bool,
}

impl PageCheck {
    pub fn is_success(&self) -> bool {
        self.status
            .is_some_and(|status| (200..300).contains(&status))
    }

    fn has_error_marker(&self) -> bool {
        self.markers.iter().any(|marker| {
            matches!(
                marker,
                Marker::CriticalError | Marker::FatalError | Marker::DatabaseError
            )
        })
    }

    pub fn in_maintenance(&self) -> bool {
        self.markers.contains(&Marker::Maintenance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReasonCode {
    /// The page answers with an error status.
    NotLoading,
    /// The page gave no answer at all.
    RequestFailed,
    FatalError,
    DatabaseError,
    Maintenance,
    /// The page had a title before and has none now.
    TitleMissing,
    /// The page's size changed by more than half.
    SizeChanged,
    /// The page is more than three times slower, and takes over two seconds.
    Slower,
    /// The page now redirects to a different host.
    RedirectedElsewhere,
}

impl ReasonCode {
    fn level(self) -> Level {
        match self {
            Self::NotLoading
            | Self::RequestFailed
            | Self::FatalError
            | Self::DatabaseError
            | Self::Maintenance => Level::Fail,
            Self::TitleMissing | Self::SizeChanged | Self::Slower | Self::RedirectedElsewhere => {
                Level::Warn
            }
        }
    }
}

/// One thing that is wrong, and on which page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    pub code: ReasonCode,
    pub url: String,
}

/// A site's health at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub level: Level,
    pub reasons: Vec<Reason>,
    pub pages: Vec<PageCheck>,
    pub checked_at: String,
    /// When the site's TLS certificate expires (full checks of https sites only).
    #[serde(default)]
    pub certificate_expires_at: Option<String>,
}

impl HealthReport {
    /// Judges a set of pages on their own, with nothing to compare against.
    pub fn from_pages(pages: Vec<PageCheck>, checked_at: String) -> Self {
        let reasons = assess(&pages);
        Self {
            level: level_of(&reasons),
            reasons,
            pages,
            checked_at,
            certificate_expires_at: None,
        }
    }

    /// This report, judged against how the site was before.
    pub fn compared_with(mut self, before: &HealthReport) -> Self {
        self.reasons = compare(before, &self);
        self.level = level_of(&self.reasons);
        self
    }

    pub fn in_maintenance(&self) -> bool {
        self.pages
            .iter()
            .any(|page| page.required && page.in_maintenance())
    }
}

fn level_of(reasons: &[Reason]) -> Level {
    reasons
        .iter()
        .map(|reason| reason.code.level())
        .max()
        .unwrap_or(Level::Ok)
}

/// What is wrong with one page, judged on its own.
fn page_problems(page: &PageCheck) -> Vec<ReasonCode> {
    let mut problems = Vec::new();
    if page.failure.is_some() {
        problems.push(ReasonCode::RequestFailed);
    } else if page.in_maintenance() {
        problems.push(ReasonCode::Maintenance);
    } else if !page.is_success() {
        problems.push(ReasonCode::NotLoading);
    }
    if page.markers.contains(&Marker::DatabaseError) {
        problems.push(ReasonCode::DatabaseError);
    }
    if page
        .markers
        .iter()
        .any(|marker| matches!(marker, Marker::CriticalError | Marker::FatalError))
    {
        problems.push(ReasonCode::FatalError);
    }
    problems
}

/// Judges pages with nothing to compare against: only the required pages count.
pub fn assess(pages: &[PageCheck]) -> Vec<Reason> {
    pages
        .iter()
        .filter(|page| page.required)
        .flat_map(|page| {
            page_problems(page).into_iter().map(|code| Reason {
                code,
                url: page.url.clone(),
            })
        })
        .collect()
}

/// Compares after with before, page by page (docs/PLAN.md §1.4).
///
/// - FAIL: it loaded before and does not now, an error message appeared, or the request now fails.
/// - WARN: the title disappeared, the size changed by more than 50%, it is more than three
///   times slower (and over two seconds), or it now redirects to a different host.
pub fn compare(before: &HealthReport, after: &HealthReport) -> Vec<Reason> {
    let mut reasons = Vec::new();
    for now in &after.pages {
        let then = before.pages.iter().find(|page| page.url == now.url);
        let codes = match then {
            Some(then) => compare_page(then, now),
            // A page that was not checked before is judged on its own.
            None if now.required => page_problems(now),
            None => Vec::new(),
        };
        reasons.extend(codes.into_iter().map(|code| Reason {
            code,
            url: now.url.clone(),
        }));
    }
    reasons
}

/// What changed for the worse on one page.
fn compare_page(then: &PageCheck, now: &PageCheck) -> Vec<ReasonCode> {
    let mut found = Vec::new();

    // Fail: things that got worse.
    if now.failure.is_some() && then.failure.is_none() {
        found.push(ReasonCode::RequestFailed);
    } else if now.in_maintenance() && !then.in_maintenance() {
        found.push(ReasonCode::Maintenance);
    } else if then.is_success() && !now.is_success() && now.failure.is_none() {
        found.push(ReasonCode::NotLoading);
    }
    if now.markers.contains(&Marker::DatabaseError)
        && !then.markers.contains(&Marker::DatabaseError)
    {
        found.push(ReasonCode::DatabaseError);
    }
    if now.has_error_marker()
        && !then.has_error_marker()
        && !now.markers.contains(&Marker::DatabaseError)
    {
        found.push(ReasonCode::FatalError);
    }
    // A required page that was already broken and still is: still a failure, not "fine".
    if found.is_empty() && now.required {
        found = page_problems(now);
    }
    if !found.is_empty() {
        return found;
    }

    // Warn: it loads, but looks different.
    if then.title.is_some() && now.title.is_none() {
        found.push(ReasonCode::TitleMissing);
    }
    if then.bytes > 0 && now.bytes.abs_diff(then.bytes) * 2 > then.bytes {
        found.push(ReasonCode::SizeChanged);
    }
    if now.response_ms > 2000 && now.response_ms > then.response_ms.saturating_mul(3) {
        found.push(ReasonCode::Slower);
    }
    if let (Some(host_then), Some(host_now)) = (&then.final_host, &now.final_host)
        && host_then != host_now
    {
        found.push(ReasonCode::RedirectedElsewhere);
    }
    found
}

/// Checks sites. A trait so the runner can be tested without a network.
#[async_trait]
pub trait HealthChecker: Send + Sync {
    /// The home page, any extra pages the user listed, and the login page.
    async fn full(&self, site: &Site) -> HealthReport;
    /// The home page only, made right after a change. Waits a moment first (PHP's opcache
    /// can serve the old code for a couple of seconds) and retries once before failing.
    async fn quick(&self, site: &Site) -> HealthReport;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn page(url: &str) -> PageCheck {
        PageCheck {
            url: url.to_owned(),
            status: Some(200),
            response_ms: 400,
            bytes: 50_000,
            title: Some("My Shop".into()),
            final_host: Some("example.com".into()),
            markers: vec![],
            failure: None,
            required: true,
        }
    }

    pub(crate) fn report(pages: Vec<PageCheck>) -> HealthReport {
        HealthReport::from_pages(pages, "2026-11-30T00:00:00.000Z".into())
    }

    const HOME: &str = "https://example.com/";

    fn judged(before: PageCheck, after: PageCheck) -> (Level, Vec<ReasonCode>) {
        let result = report(vec![after]).compared_with(&report(vec![before]));
        (
            result.level,
            result
                .reasons
                .into_iter()
                .map(|reason| reason.code)
                .collect(),
        )
    }

    #[test]
    fn unchanged_is_ok() {
        assert_eq!(judged(page(HOME), page(HOME)), (Level::Ok, vec![]));
        // Small differences are normal.
        let slightly = PageCheck {
            bytes: 60_000,
            response_ms: 900,
            ..page(HOME)
        };
        assert_eq!(judged(page(HOME), slightly), (Level::Ok, vec![]));
    }

    #[test]
    fn fail_when_it_loaded_before_and_does_not_now() {
        for status in [500, 503, 404, 403] {
            let after = PageCheck {
                status: Some(status),
                ..page(HOME)
            };
            assert_eq!(
                judged(page(HOME), after),
                (Level::Fail, vec![ReasonCode::NotLoading]),
                "status {status}"
            );
        }
    }

    #[test]
    fn fail_when_an_error_message_appeared() {
        let critical = PageCheck {
            status: Some(500),
            markers: vec![Marker::CriticalError],
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), critical),
            (
                Level::Fail,
                vec![ReasonCode::NotLoading, ReasonCode::FatalError]
            )
        );
        // Some hosts answer 200 while showing the error.
        let fatal_with_200 = PageCheck {
            markers: vec![Marker::FatalError],
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), fatal_with_200),
            (Level::Fail, vec![ReasonCode::FatalError])
        );
        let database = PageCheck {
            status: Some(500),
            markers: vec![Marker::DatabaseError],
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), database),
            (
                Level::Fail,
                vec![ReasonCode::NotLoading, ReasonCode::DatabaseError]
            )
        );
    }

    #[test]
    fn fail_when_the_request_now_fails() {
        for failure in [Failure::Timeout, Failure::Unreachable, Failure::Tls] {
            let after = PageCheck {
                status: None,
                failure: Some(failure),
                title: None,
                bytes: 0,
                ..page(HOME)
            };
            assert_eq!(
                judged(page(HOME), after),
                (Level::Fail, vec![ReasonCode::RequestFailed])
            );
        }
    }

    #[test]
    fn fail_when_stuck_in_maintenance_mode() {
        let after = PageCheck {
            status: Some(503),
            markers: vec![Marker::Maintenance],
            ..page(HOME)
        };
        let result = report(vec![after.clone()]).compared_with(&report(vec![page(HOME)]));
        assert_eq!(result.level, Level::Fail);
        assert_eq!(result.reasons[0].code, ReasonCode::Maintenance);
        assert!(result.in_maintenance());
    }

    #[test]
    fn warn_when_the_title_disappeared() {
        let after = PageCheck {
            title: None,
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), after),
            (Level::Warn, vec![ReasonCode::TitleMissing])
        );
        // A site that never had a title is not warned about.
        let never = PageCheck {
            title: None,
            ..page(HOME)
        };
        assert_eq!(judged(never.clone(), never), (Level::Ok, vec![]));
    }

    #[test]
    fn warn_when_the_size_changed_by_more_than_half() {
        for (bytes, expected) in [
            (24_000, Level::Warn),
            (76_000, Level::Warn),
            (25_000, Level::Ok),
            (75_000, Level::Ok),
        ] {
            let after = PageCheck {
                bytes,
                ..page(HOME)
            };
            assert_eq!(
                judged(page(HOME), after).0,
                expected,
                "{bytes} bytes after 50000"
            );
        }
    }

    #[test]
    fn warn_when_more_than_three_times_slower_and_over_two_seconds() {
        let slow = PageCheck {
            response_ms: 2500,
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), slow),
            (Level::Warn, vec![ReasonCode::Slower])
        );
        // Three times slower but still fast is fine; over two seconds but not three times slower is fine.
        let still_fast = PageCheck {
            response_ms: 1500,
            ..page(HOME)
        };
        assert_eq!(judged(page(HOME), still_fast).0, Level::Ok);
        let was_slow = PageCheck {
            response_ms: 1000,
            ..page(HOME)
        };
        assert_eq!(
            judged(
                was_slow,
                PageCheck {
                    response_ms: 2900,
                    ..page(HOME)
                }
            )
            .0,
            Level::Ok
        );
    }

    #[test]
    fn warn_when_it_now_redirects_to_another_host() {
        let after = PageCheck {
            final_host: Some("parked.example.net".into()),
            ..page(HOME)
        };
        assert_eq!(
            judged(page(HOME), after),
            (Level::Warn, vec![ReasonCode::RedirectedElsewhere])
        );
    }

    #[test]
    fn a_site_that_was_already_failing_is_unhealthy_before_the_run() {
        let broken = PageCheck {
            status: Some(500),
            markers: vec![Marker::CriticalError],
            ..page(HOME)
        };
        let before = report(vec![broken.clone()]);
        assert_eq!(before.level, Level::Fail, "judged on its own");
        // Still broken afterwards is still a failure, not "nothing changed, so fine".
        assert_eq!(
            report(vec![broken]).compared_with(&before).level,
            Level::Fail
        );
        // And a site that was broken and now loads is healthy.
        assert_eq!(
            report(vec![page(HOME)]).compared_with(&before).level,
            Level::Ok
        );
    }

    #[test]
    fn the_login_page_only_counts_when_it_gets_worse() {
        let login = "https://example.com/wp-login.php";
        let hidden = PageCheck {
            status: Some(404),
            required: false,
            ..page(login)
        };
        // A hidden login page (404) does not make a site unhealthy on its own…
        let before = report(vec![page(HOME), hidden.clone()]);
        assert_eq!(before.level, Level::Ok);
        assert_eq!(
            report(vec![page(HOME), hidden])
                .compared_with(&before)
                .level,
            Level::Ok
        );
        // …but a login page that worked and now shows an error is a failure (admin-only breakage).
        let working = PageCheck {
            required: false,
            ..page(login)
        };
        let broken = PageCheck {
            status: Some(500),
            markers: vec![Marker::CriticalError],
            required: false,
            ..page(login)
        };
        let result =
            report(vec![page(HOME), broken]).compared_with(&report(vec![page(HOME), working]));
        assert_eq!(result.level, Level::Fail);
        assert!(result.reasons.iter().all(|reason| reason.url == login));
    }

    #[test]
    fn the_worst_page_decides_and_each_reason_names_its_page() {
        let cart = "https://example.com/cart";
        let before = report(vec![page(HOME), page(cart)]);
        let after = report(vec![
            PageCheck {
                title: None,
                ..page(HOME)
            },
            PageCheck {
                status: Some(500),
                ..page(cart)
            },
        ])
        .compared_with(&before);
        assert_eq!(after.level, Level::Fail);
        let reasons: Vec<(ReasonCode, &str)> = after
            .reasons
            .iter()
            .map(|reason| (reason.code, reason.url.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (ReasonCode::TitleMissing, HOME),
                (ReasonCode::NotLoading, cart)
            ]
        );
    }

    #[test]
    fn finds_the_error_texts_wordpress_shows() {
        assert_eq!(
            Marker::find_in("<p>There has been a critical error on this website.</p>"),
            [Marker::CriticalError]
        );
        assert_eq!(
            Marker::find_in("<b>Fatal error</b>: Uncaught Error"),
            [Marker::FatalError]
        );
        assert_eq!(
            Marker::find_in("<h1>Error establishing a database connection</h1>"),
            [Marker::DatabaseError]
        );
        assert_eq!(
            Marker::find_in(
                "Briefly unavailable for scheduled maintenance. Check back in a minute."
            ),
            [Marker::Maintenance]
        );
        assert_eq!(Marker::find_in("<title>My Shop</title> all good"), []);
    }

    #[test]
    fn the_stored_shape_has_a_lowercase_level_for_the_frontend() {
        let value = serde_json::to_value(report(vec![page(HOME)])).expect("json");
        assert_eq!(value["level"], "ok");
        assert_eq!(value["pages"][0]["responseMs"], 400);
        let back: HealthReport = serde_json::from_value(value).expect("round trip");
        assert_eq!(back.level, Level::Ok);
    }
}
