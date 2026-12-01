//! Fetching pages for a health check.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::redirect::Policy;

use super::{Failure, HealthChecker, HealthReport, Marker, PageCheck};
use crate::clock;
use crate::db::sites::Site;
use crate::sites::probe::title_of;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECTS: usize = 5;
/// Pages are read up to this size; the rest is not needed to judge them.
const MAX_BODY_BYTES: usize = 5 * 1024 * 1024;

/// Checks sites over HTTP from this computer.
#[derive(Debug, Clone)]
pub struct HttpHealth {
    /// How long a quick check waits before looking, so PHP's opcache has let go of old code.
    pub settle: Duration,
    /// How long a quick check waits before its one retry.
    pub retry_after: Duration,
}

impl Default for HttpHealth {
    fn default() -> Self {
        Self {
            settle: Duration::from_secs(3),
            retry_after: Duration::from_secs(3),
        }
    }
}

fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(Policy::limited(MAX_REDIRECTS))
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

/// Adds `fp=<time>` so caches in front of the site do not answer with an old page.
fn with_cache_buster(url: &str, stamp: u128) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}fp={stamp}")
}

fn classify(error: &reqwest::Error) -> Failure {
    use std::error::Error as _;
    if error.is_timeout() {
        return Failure::Timeout;
    }
    let mut source = error.source();
    while let Some(cause) = source {
        let text = cause.to_string().to_lowercase();
        if text.contains("certificate") || text.contains("tls") || text.contains("handshake") {
            return Failure::Tls;
        }
        source = cause.source();
    }
    Failure::Unreachable
}

/// Fetches one page and records what it looked like.
pub async fn check_page(url: &str, required: bool) -> PageCheck {
    let failed = |failure: Failure, started: Instant| PageCheck {
        url: url.to_owned(),
        status: None,
        response_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        bytes: 0,
        title: None,
        final_host: None,
        markers: vec![],
        failure: Some(failure),
        required,
    };
    let started = Instant::now();
    let Some(client) = client() else {
        return failed(Failure::Unreachable, started);
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    let mut response = match client.get(with_cache_buster(url, stamp)).send().await {
        Ok(response) => response,
        Err(error) => return failed(classify(&error), started),
    };
    let status = response.status().as_u16();
    let final_host = response.url().host_str().map(str::to_owned);
    let mut body = Vec::new();
    while body.len() < MAX_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            Ok(None) | Err(_) => break,
        }
    }
    let response_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let text = String::from_utf8_lossy(&body);
    PageCheck {
        url: url.to_owned(),
        status: Some(status),
        response_ms,
        bytes: body.len() as u64,
        title: title_of(&text, &text.to_ascii_lowercase()),
        final_host,
        markers: Marker::find_in(&text),
        failure: None,
        required,
    }
}

/// When an https site's certificate expires, from one request to its home page.
async fn certificate_expiry(url: &str) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .tls_info(true)
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let response = client.head(url).send().await.ok()?;
    let info = response.extensions().get::<reqwest::tls::TlsInfo>()?;
    super::cert::not_after(info.peer_certificate()?)
}

fn home_of(site: &Site) -> String {
    format!("{}/", site.url.trim_end_matches('/'))
}

#[async_trait]
impl HealthChecker for HttpHealth {
    async fn full(&self, site: &Site) -> HealthReport {
        let mut pages = vec![check_page(&home_of(site), true).await];
        for extra in &site.extra_check_urls {
            pages.push(check_page(extra, true).await);
        }
        // Some broken plugins only break the admin side; the login page shows that.
        pages.push(
            check_page(
                &format!("{}/wp-login.php", site.url.trim_end_matches('/')),
                false,
            )
            .await,
        );
        let mut report = HealthReport::from_pages(pages, clock::now());
        report.certificate_expires_at = certificate_expiry(&home_of(site)).await;
        report
    }

    async fn quick(&self, site: &Site) -> HealthReport {
        tokio::time::sleep(self.settle).await;
        let home = home_of(site);
        let mut report =
            HealthReport::from_pages(vec![check_page(&home, true).await], clock::now());
        if report.level == super::Level::Fail {
            // A single blip should not roll back an update.
            tokio::time::sleep(self.retry_after).await;
            report = HealthReport::from_pages(vec![check_page(&home, true).await], clock::now());
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::Level;

    #[test]
    fn adds_a_cache_buster_to_any_address() {
        assert_eq!(
            with_cache_buster("https://example.com/", 42),
            "https://example.com/?fp=42"
        );
        assert_eq!(
            with_cache_buster("https://example.com/?page=2", 42),
            "https://example.com/?page=2&fp=42"
        );
    }

    #[tokio::test]
    async fn a_page_that_does_not_answer_is_recorded_as_a_failure() {
        // Nothing listens on port 9 of this computer.
        let page = check_page("http://127.0.0.1:9/", true).await;
        assert_eq!(
            (page.status, page.failure),
            (None, Some(Failure::Unreachable))
        );
        assert_eq!(
            HealthReport::from_pages(vec![page], clock::now()).level,
            Level::Fail
        );
    }

    /// Needs the docker sites from `dev/` (`./dev/setup.sh`).
    #[tokio::test]
    #[ignore = "needs the dev/ docker sites"]
    async fn checks_the_dev_site_home_and_login_pages() {
        let home = check_page("http://localhost:8081/", true).await;
        assert_eq!((home.status, home.failure), (Some(200), None));
        assert_eq!(home.title.as_deref(), Some("FleetPress SSH test site"));
        assert_eq!(home.final_host.as_deref(), Some("localhost"));
        assert!(home.bytes > 1000 && home.markers.is_empty());
        let login = check_page("http://localhost:8081/wp-login.php", false).await;
        assert_eq!(login.status, Some(200));
        let missing = check_page("http://localhost:8081/no-such-page-xyz/", true).await;
        assert_eq!(missing.status, Some(404));
        assert_eq!(
            HealthReport::from_pages(vec![missing], clock::now()).level,
            Level::Fail
        );
    }
}
