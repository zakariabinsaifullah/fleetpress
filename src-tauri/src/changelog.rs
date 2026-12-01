//! "What's new" for a waiting plugin update (Phase 10.7), from the WordPress.org plugin
//! directory. Only the plugin's slug is sent. The changelog's HTML is turned into plain
//! text here, so nothing from it is ever rendered as HTML in the app.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult, code};
use crate::sites::validate::is_slug;
use crate::transport::connector::pair::version_at_least;

const CACHE_FOR: Duration = Duration::from_secs(6 * 60 * 60);
const MAX_VERSIONS: usize = 10;
const MAX_LINES: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogEntry {
    pub version: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changelog {
    /// False for plugins not on WordPress.org (premium, custom).
    pub available: bool,
    pub entries: Vec<ChangelogEntry>,
    /// When the newest version on WordPress.org was released, as it reports it.
    pub last_updated: Option<String>,
    pub url: String,
}

static CACHE: LazyLock<Mutex<HashMap<String, (Instant, Value)>>> = LazyLock::new(Mutex::default);

fn decode_entities(text: &str) -> String {
    text.replace("&#8211;", "–")
        .replace("&#8212;", "—")
        .replace("&#8217;", "’")
        .replace("&#8216;", "‘")
        .replace("&#8220;", "“")
        .replace("&#8221;", "”")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Plain text of an HTML fragment: tags dropped, entities decoded, spaces tidied.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    decode_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The changelog entries newer than `from`, up to and including `to`, newest first.
pub fn entries_between(changelog_html: &str, from: &str, to: &str) -> Vec<ChangelogEntry> {
    let mut entries = Vec::new();
    // Each version starts with an <h4> (sometimes <h3>) heading.
    let mut rest = changelog_html;
    let mut sections: Vec<(String, String)> = Vec::new();
    while let Some(start) = rest.find("<h4>").or_else(|| rest.find("<h3>")) {
        let after = &rest[start + 4..];
        let Some(end) = after.find("</h4>").or_else(|| after.find("</h3>")) else {
            break;
        };
        let heading = plain(&after[..end]);
        let body_start = &after[end + 5..];
        let body_end = body_start
            .find("<h4>")
            .or_else(|| body_start.find("<h3>"))
            .unwrap_or(body_start.len());
        sections.push((heading, body_start[..body_end].to_owned()));
        rest = &body_start[body_end..];
    }
    for (heading, body) in sections {
        // "5.7.2" or "5.7.2 – 19 August 2026": the version is the first word.
        let version = heading
            .split(|c: char| c.is_whitespace() || c == '–' || c == '(')
            .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .unwrap_or_default()
            .to_owned();
        if version.is_empty() || version_at_least(from, &version) || !version_at_least(to, &version)
        {
            continue;
        }
        let mut lines: Vec<String> = Vec::new();
        for piece in body.split("<li>").skip(1) {
            let line = plain(piece.split("</li>").next().unwrap_or_default());
            if !line.is_empty() {
                lines.push(line);
            }
        }
        if lines.is_empty() {
            let line = plain(&body);
            if !line.is_empty() {
                lines.push(line);
            }
        }
        lines.truncate(MAX_LINES);
        entries.push(ChangelogEntry { version, lines });
        if entries.len() == MAX_VERSIONS {
            break;
        }
    }
    entries
}

async fn plugin_info(slug: &str) -> AppResult<Value> {
    if let Ok(cache) = CACHE.lock()
        && let Some((at, value)) = cache.get(slug)
        && at.elapsed() < CACHE_FOR
    {
        return Ok(value.clone());
    }
    let mut url = reqwest::Url::parse("https://api.wordpress.org/plugins/info/1.2/")
        .map_err(|error| AppError::Internal(error.to_string()))?;
    url.query_pairs_mut()
        .append_pair("action", "plugin_information")
        .append_pair("request[slug]", slug)
        .append_pair("request[fields][sections]", "1");
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| AppError::Internal(error.to_string()))?
        .get(url)
        .send()
        .await
        .map_err(|error| AppError::Site {
            code: code::CHANGELOG_UNAVAILABLE,
            message: "WordPress.org could not be reached.".into(),
            hint: Some("Check your internet connection, then try again."),
            detail: Some(error.to_string()),
        })?;
    let value: Value = response.json().await.unwrap_or(Value::Null);
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(slug.to_owned(), (Instant::now(), value.clone()));
    }
    Ok(value)
}

/// What changed between the installed and the offered version of a plugin.
pub async fn for_update(slug: &str, from: &str, to: &str) -> AppResult<Changelog> {
    if !is_slug(slug) {
        return Err(AppError::Validation {
            code: code::INVALID_SLUG,
            message: "That is not a valid plugin name.".into(),
        });
    }
    let info = plugin_info(slug).await?;
    let url = format!("https://wordpress.org/plugins/{slug}/#developers");
    let Some(html) = info.pointer("/sections/changelog").and_then(Value::as_str) else {
        return Ok(Changelog {
            available: false,
            entries: Vec::new(),
            last_updated: None,
            url,
        });
    };
    Ok(Changelog {
        available: true,
        entries: entries_between(html, from, to),
        last_updated: info["last_updated"].as_str().map(str::to_owned),
        url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape WordPress.org returns (from akismet, shortened).
    const SAMPLE: &str = "<h4>5.7.2</h4>\n<p><em>Release Date &#8211; 19 August 2026</em></p>\n<ul>\n<li>Fix Fluent Forms integration on WordPress versions older than 6.1.</li>\n</ul>\n<h4>5.7.1</h4>\n<p><em>Release Date &#8211; 17 August 2026</em></p>\n<ul>\n<li>Fix link styling &amp; hover previews.</li>\n<li>Display external links consistently.</li>\n</ul>\n<h4>5.7</h4>\n<ul>\n<li>Add Abilities API support.</li>\n</ul>\n<h4>5.6</h4>\n<ul><li>Old change.</li></ul>";

    #[test]
    fn takes_only_the_versions_between_installed_and_offered() {
        let entries = entries_between(SAMPLE, "5.7", "5.7.2");
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.version.as_str())
                .collect::<Vec<_>>(),
            ["5.7.2", "5.7.1"]
        );
        assert_eq!(
            entries[1].lines,
            [
                "Fix link styling & hover previews.",
                "Display external links consistently."
            ]
        );
    }

    #[test]
    fn nothing_from_the_changelog_stays_html() {
        let hostile = "<h4>2.0</h4><ul><li><script>alert(1)</script>Safer <b>now</b></li></ul>";
        let entries = entries_between(hostile, "1.0", "2.0");
        assert_eq!(entries[0].lines, ["alert(1)Safer now"]);
        assert!(!entries[0].lines[0].contains('<'));
    }

    #[test]
    fn headings_with_dates_and_missing_versions_are_handled() {
        let dated = "<h4>3.1 &#8211; 2026-11-01</h4><p>One fix.</p>";
        assert_eq!(entries_between(dated, "3.0", "3.1")[0].lines, ["One fix."]);
        assert!(entries_between("<p>No headings</p>", "1", "2").is_empty());
    }
}
