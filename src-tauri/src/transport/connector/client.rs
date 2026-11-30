//! The HTTP client for the connector plugin's REST API.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, DATE, LOCATION};
use reqwest::redirect::Policy;
use serde_json::Value;

use super::errors;
use super::signing::{self, ConnectorKey, percent_encode};
use crate::db::sites::RouteStyle;
use crate::error::{AppError, AppResult};
use crate::sites::url::is_insecure_remote;

const REST_PREFIX: &str = "/fleetpress/v1";
/// Reading information.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Updates, backups and restores.
pub const WORK_TIMEOUT: Duration = Duration::from_secs(300);
const JSON: &str = "application/json";
const BINARY: &str = "application/octet-stream";

/// What a request carries.
pub enum Payload<'a> {
    None,
    Json(&'a Value),
    /// Raw bytes, such as a plugin zip. Never multipart, so the bytes can be signed.
    Bytes(&'a [u8]),
}

/// Builds the address of a REST route in the given URL style.
///
/// - pretty: `{site}/wp-json/fleetpress/v1/info?refresh=1`
/// - query:  `{site}/?rest_route=/fleetpress/v1/info&refresh=1`
pub fn route_url(site_url: &str, style: RouteStyle, route: &str, query: &[(&str, &str)]) -> String {
    let extra: Vec<String> = query
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect();
    let site = site_url.trim_end_matches('/');
    match style {
        RouteStyle::Pretty => {
            let tail = if extra.is_empty() {
                String::new()
            } else {
                format!("?{}", extra.join("&"))
            };
            format!("{site}/wp-json{REST_PREFIX}{route}{tail}")
        }
        RouteStyle::Query => {
            let mut parts = vec![format!("rest_route={REST_PREFIX}{route}")];
            parts.extend(extra);
            format!("{site}/?{}", parts.join("&"))
        }
    }
}

fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        // A redirect would drop a POST's body, and the signature is for this address.
        .redirect(Policy::none())
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| AppError::Internal(format!("could not build the HTTP client: {error}")))
}

/// The connector only talks over HTTPS, except to this computer (development).
pub fn require_secure(site_url: &str) -> AppResult<()> {
    if is_insecure_remote(site_url) {
        Err(errors::needs_https())
    } else {
        Ok(())
    }
}

/// How far the site's clock (from its `Date` header) is from this computer's, in seconds.
fn clock_skew(response: &reqwest::Response) -> Option<i64> {
    let date = response.headers().get(DATE)?.to_str().ok()?;
    let theirs = time::OffsetDateTime::parse(date, &time::format_description::well_known::Rfc2822)
        .ok()?
        .unix_timestamp();
    let ours = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()?;
    Some(ours - theirs)
}

/// Reads a response: JSON on success, a friendly error otherwise.
async fn read(response: reqwest::Response) -> AppResult<Value> {
    let status = response.status();
    let skew = clock_skew(&response);
    let location = response
        .headers()
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response
        .text()
        .await
        .map_err(|error| errors::from_network(&error))?;
    if status.is_success() {
        // A success that is not JSON is a page from something in front of WordPress.
        return serde_json::from_str(&body)
            .map_err(|_| errors::from_response(403, &body, None, skew));
    }
    Err(errors::from_response(
        status.as_u16(),
        &body,
        location.as_deref(),
        skew,
    ))
}

/// Sends an unsigned request. Only pairing and finding the URL style use this.
async fn send_unsigned(
    site_url: &str,
    style: RouteStyle,
    method: Method,
    route: &str,
    body: Option<&Value>,
) -> AppResult<Value> {
    require_secure(site_url)?;
    let mut request = http()?
        .request(method, route_url(site_url, style, route, &[]))
        .timeout(READ_TIMEOUT);
    if let Some(body) = body {
        request = request.header(CONTENT_TYPE, JSON).body(body.to_string());
    }
    read(
        request
            .send()
            .await
            .map_err(|error| errors::from_network(&error))?,
    )
    .await
}

/// Finds which URL style reaches the plugin on this site.
///
/// An unsigned request to `/info` must be refused by the plugin itself (`fleetpress_unauthorized`).
/// That refusal proves the route exists and that nothing in front of WordPress swallowed it.
pub async fn find_route_style(site_url: &str) -> AppResult<RouteStyle> {
    let mut first_error = None;
    for style in [RouteStyle::Pretty, RouteStyle::Query] {
        match send_unsigned(site_url, style, Method::GET, "/info", None).await {
            Err(error) if error.code() == crate::error::code::CONNECTOR_UNAUTHORIZED => {
                return Ok(style);
            }
            Err(error) if error.code() == crate::error::code::CONNECTOR_CLOCK_WRONG => {
                return Ok(style);
            }
            Err(error) => first_error = first_error.or(Some(error)),
            // The plugin never answers `/info` without a signature.
            Ok(_) => {
                first_error = first_error.or_else(|| {
                    Some(errors::blocked(
                        "the site answered an unsigned request".into(),
                    ))
                })
            }
        }
    }
    Err(first_error.unwrap_or_else(|| errors::not_installed("no answer".into())))
}

/// Sends the pairing request (unsigned; protected by the single-use code).
pub async fn pair_request(site_url: &str, style: RouteStyle, body: &Value) -> AppResult<Value> {
    send_unsigned(site_url, style, Method::POST, "/pair", Some(body)).await
}

/// A paired site: where it is, how to reach its REST API, and the key to sign with.
#[derive(Debug)]
pub struct ConnectorClient {
    http: reqwest::Client,
    site_url: String,
    style: RouteStyle,
    key_id: String,
    key: ConnectorKey,
}

impl ConnectorClient {
    pub fn new(
        site_url: &str,
        style: RouteStyle,
        key_id: &str,
        key: ConnectorKey,
    ) -> AppResult<Self> {
        require_secure(site_url)?;
        Ok(Self {
            http: http()?,
            site_url: site_url.to_owned(),
            style,
            key_id: key_id.to_owned(),
            key,
        })
    }

    /// Sends one signed request to a REST route.
    pub async fn send(
        &self,
        method: Method,
        route: &str,
        query: &[(&str, &str)],
        payload: Payload<'_>,
        limit: Duration,
    ) -> AppResult<Value> {
        let url = route_url(&self.site_url, self.style, route, query);
        self.send_signed(
            method,
            &url,
            &format!("{REST_PREFIX}{route}"),
            query,
            payload,
            limit,
        )
        .await
    }

    /// Sends a signed rescue request. It goes to `/?fleetpress_rescue=1`, which the
    /// must-use helper answers before normal plugins load.
    pub async fn rescue(&self, body: &Value) -> AppResult<Value> {
        let url = format!(
            "{}/?fleetpress_rescue=1",
            self.site_url.trim_end_matches('/')
        );
        self.send_signed(
            Method::POST,
            &url,
            &format!("{REST_PREFIX}/rescue"),
            &[],
            Payload::Json(body),
            READ_TIMEOUT,
        )
        .await
    }

    async fn send_signed(
        &self,
        method: Method,
        url: &str,
        signed_route: &str,
        query: &[(&str, &str)],
        payload: Payload<'_>,
        limit: Duration,
    ) -> AppResult<Value> {
        let (bytes, content_type): (Vec<u8>, Option<&str>) = match payload {
            Payload::None => (Vec::new(), None),
            Payload::Json(value) => (value.to_string().into_bytes(), Some(JSON)),
            Payload::Bytes(bytes) => (bytes.to_vec(), Some(BINARY)),
        };
        let is_read = method == Method::GET;
        // A read that got no answer is safe to try once more. A change is never repeated.
        let attempts = if is_read { 2 } else { 1 };
        let mut last = errors::timeout();
        for _ in 0..attempts {
            // Each attempt is signed afresh: a nonce can be used only once.
            let signed = signing::sign_request(
                &self.key,
                &self.key_id,
                method.as_str(),
                signed_route,
                query,
                &bytes,
            );
            let mut request = self
                .http
                .request(method.clone(), url)
                .timeout(limit)
                .header(signing::HEADER_KEY_ID, &signed.key_id)
                .header(signing::HEADER_TIMESTAMP, &signed.timestamp)
                .header(signing::HEADER_NONCE, &signed.nonce)
                .header(signing::HEADER_SIGNATURE, &signed.signature);
            if let Some(content_type) = content_type {
                request = request
                    .header(CONTENT_TYPE, content_type)
                    .body(bytes.clone());
            }
            match request.send().await {
                Ok(response) => return read(response).await,
                Err(error) => last = errors::from_network(&error),
            }
        }
        Err(last)
    }

    pub async fn get(&self, route: &str, query: &[(&str, &str)]) -> AppResult<Value> {
        self.send(Method::GET, route, query, Payload::None, READ_TIMEOUT)
            .await
    }

    pub async fn post(&self, route: &str, body: &Value, limit: Duration) -> AppResult<Value> {
        self.send(Method::POST, route, &[], Payload::Json(body), limit)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_addresses_in_both_url_styles() {
        let site = "https://example.com/blog/";
        assert_eq!(
            route_url(site, RouteStyle::Pretty, "/info", &[]),
            "https://example.com/blog/wp-json/fleetpress/v1/info"
        );
        assert_eq!(
            route_url(site, RouteStyle::Pretty, "/updates", &[("refresh", "1")]),
            "https://example.com/blog/wp-json/fleetpress/v1/updates?refresh=1"
        );
        assert_eq!(
            route_url(site, RouteStyle::Query, "/info", &[]),
            "https://example.com/blog/?rest_route=/fleetpress/v1/info"
        );
        assert_eq!(
            route_url(
                site,
                RouteStyle::Query,
                "/plugin/install",
                &[("activate", "1"), ("operation_id", "a b")]
            ),
            "https://example.com/blog/?rest_route=/fleetpress/v1/plugin/install&activate=1&operation_id=a%20b"
        );
    }

    #[test]
    fn refuses_plain_http_except_to_this_computer() {
        let key = || ConnectorKey::generate();
        assert_eq!(
            ConnectorClient::new("http://example.com", RouteStyle::Pretty, "k", key())
                .expect_err("http")
                .code(),
            "connector_needs_https"
        );
        assert!(
            ConnectorClient::new("https://example.com", RouteStyle::Pretty, "k", key()).is_ok()
        );
        assert!(
            ConnectorClient::new("http://localhost:8082", RouteStyle::Pretty, "k", key()).is_ok()
        );
        assert_eq!(
            require_secure("http://192.168.1.10")
                .expect_err("lan")
                .code(),
            "connector_needs_https"
        );
    }

    #[tokio::test]
    async fn a_site_that_does_not_answer_is_reported_as_unreachable() {
        // Nothing listens on port 9 of this computer.
        let client = ConnectorClient::new(
            "http://127.0.0.1:9",
            RouteStyle::Pretty,
            "k",
            ConnectorKey::generate(),
        )
        .expect("client");
        assert_eq!(
            client
                .get("/info", &[])
                .await
                .expect_err("no answer")
                .code(),
            "connector_unreachable"
        );
        assert_eq!(
            find_route_style("http://127.0.0.1:9")
                .await
                .expect_err("no answer")
                .code(),
            "connector_unreachable"
        );
    }
}
