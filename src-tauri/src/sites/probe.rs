//! A quick look at a site's address from this computer: does it answer, and does it look
//! like WordPress? Used when adding a site. The full health check is Phase 5.

use std::error::Error as _;
use std::time::Duration;

use reqwest::redirect::Policy;
use serde::Serialize;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECTS: usize = 5;
/// Enough of the page to find the title and WordPress markers.
const MAX_BODY_BYTES: usize = 512 * 1024;
const MAX_TITLE_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProbeProblem {
    /// No answer within 20 seconds.
    Timeout,
    /// The name does not exist or the server refused the connection.
    Unreachable,
    /// The security certificate was rejected.
    Tls,
    /// The server answered with an error status.
    HttpError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeReport {
    /// The site answered with a success status.
    pub reachable: bool,
    pub status: Option<u16>,
    /// Where the request ended up after redirects.
    pub final_url: Option<String>,
    pub looks_like_wordpress: bool,
    pub title: Option<String>,
    pub problem: Option<ProbeProblem>,
}

impl ProbeReport {
    fn failed(problem: ProbeProblem) -> Self {
        Self {
            reachable: false,
            status: None,
            final_url: None,
            looks_like_wordpress: false,
            title: None,
            problem: Some(problem),
        }
    }
}

/// Fetches the page at `url`. Never fails: a site that cannot be reached is a report, not an error.
pub async fn probe(url: &str) -> ProbeReport {
    let client = match reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(Policy::limited(MAX_REDIRECTS))
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            tracing::error!(%error, "could not build the HTTP client");
            return ProbeReport::failed(ProbeProblem::Unreachable);
        }
    };

    let mut response = match client.get(url).send().await {
        Ok(response) => response,
        Err(error) => return ProbeReport::failed(classify(&error)),
    };

    let status = response.status();
    let final_url = response.url().to_string();
    let link_header: String = response
        .headers()
        .get_all(reqwest::header::LINK)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect::<Vec<_>>()
        .join(", ");

    let mut body = Vec::new();
    while body.len() < MAX_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            Ok(None) | Err(_) => break,
        }
    }
    let page = analyze(&link_header, &String::from_utf8_lossy(&body));

    ProbeReport {
        reachable: status.is_success(),
        status: Some(status.as_u16()),
        final_url: Some(final_url),
        looks_like_wordpress: page.looks_like_wordpress,
        title: page.title,
        problem: (!status.is_success()).then_some(ProbeProblem::HttpError),
    }
}

fn classify(error: &reqwest::Error) -> ProbeProblem {
    if error.is_timeout() {
        return ProbeProblem::Timeout;
    }
    let mut source = error.source();
    while let Some(cause) = source {
        let text = cause.to_string().to_lowercase();
        if text.contains("certificate") || text.contains("tls") || text.contains("handshake") {
            return ProbeProblem::Tls;
        }
        source = cause.source();
    }
    ProbeProblem::Unreachable
}

#[derive(Debug, PartialEq, Eq)]
struct PageFacts {
    looks_like_wordpress: bool,
    title: Option<String>,
}

/// Reads what we need from a page: WordPress markers and the `<title>`.
fn analyze(link_header: &str, body: &str) -> PageFacts {
    let lower = body.to_ascii_lowercase();
    let looks_like_wordpress = link_header.contains("api.w.org")
        || [
            "/wp-content/",
            "/wp-includes/",
            "api.w.org",
            "content=\"wordpress",
        ]
        .iter()
        .any(|marker| lower.contains(marker));
    PageFacts {
        looks_like_wordpress,
        title: title_of(body, &lower),
    }
}

pub(crate) fn title_of(body: &str, lower: &str) -> Option<String> {
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    let raw = body.get(start..end)?;
    let text = decode_entities(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
    let title: String = text.chars().take(MAX_TITLE_CHARS).collect();
    (!title.is_empty()).then_some(title)
}

fn decode_entities(text: &str) -> String {
    [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#039;", "'"),
        ("&#39;", "'"),
        ("&#8211;", "–"),
        ("&#8212;", "—"),
        ("&#8217;", "’"),
        ("&nbsp;", " "),
    ]
    .iter()
    .fold(text.to_owned(), |text, (entity, character)| {
        text.replace(entity, character)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_wordpress_from_page_markers_or_the_link_header() {
        let themed = r#"<html><head><link rel="stylesheet" href="https://example.com/wp-content/themes/x/style.css"></head></html>"#;
        let generator = r#"<meta name="generator" content="WordPress 6.8.3" />"#;
        let plain = "<html><head><title>Hello</title></head><body>Just a page</body></html>";

        assert!(analyze("", themed).looks_like_wordpress);
        assert!(analyze("", generator).looks_like_wordpress);
        assert!(
            analyze(
                r#"<https://example.com/wp-json/>; rel="https://api.w.org/""#,
                plain
            )
            .looks_like_wordpress
        );
        assert!(!analyze("", plain).looks_like_wordpress);
        assert!(!analyze("", "").looks_like_wordpress);
    }

    #[test]
    fn reads_and_tidies_the_title() {
        let cases = [
            ("<title>My Shop</title>", Some("My Shop")),
            ("<TITLE>\n  My   Shop \n</TITLE>", Some("My Shop")),
            (
                r#"<title data-x="1">Tom &amp; Jerry &#8211; Home</title>"#,
                Some("Tom & Jerry – Home"),
            ),
            ("<title>আমার দোকান</title>", Some("আমার দোকান")),
            ("<title></title>", None),
            ("<p>no title here</p>", None),
            ("<title>never closed", None),
        ];
        for (body, expected) in cases {
            assert_eq!(analyze("", body).title.as_deref(), expected, "{body}");
        }
        let long = format!("<title>{}</title>", "x".repeat(500));
        assert_eq!(
            analyze("", &long).title.map(|title| title.chars().count()),
            Some(MAX_TITLE_CHARS)
        );
    }

    /// Needs the docker sites from `dev/` (`./dev/setup.sh`).
    #[tokio::test]
    #[ignore = "needs the dev/ docker sites"]
    async fn recognises_the_dev_wordpress_sites() {
        for (url, title) in [
            ("http://localhost:8081", "FleetPress SSH test site"),
            ("http://localhost:8082", "FleetPress Plugin test site"),
        ] {
            let report = probe(url).await;
            assert!(
                report.reachable && report.looks_like_wordpress,
                "{url}: {report:?}"
            );
            assert_eq!(report.status, Some(200));
            assert_eq!(report.title.as_deref(), Some(title));
            assert_eq!(report.problem, None);
        }
        // A page that exists on the site but is not found: reachable is false, with the status.
        let missing = probe("http://localhost:8081/no-such-page-xyz").await;
        assert_eq!(
            (missing.reachable, missing.status, missing.problem),
            (false, Some(404), Some(ProbeProblem::HttpError))
        );
    }

    #[tokio::test]
    async fn an_address_that_does_not_answer_is_a_report_not_an_error() {
        // Port 9 on this computer: nothing listens there, so the connection is refused at once.
        let report = probe("http://127.0.0.1:9").await;
        assert_eq!(report, ProbeReport::failed(ProbeProblem::Unreachable));
    }
}
