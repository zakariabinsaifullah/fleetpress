//! The local tool API (Phase 8.2): how the MCP sidecar reaches FleetPress's tools while a
//! Claude Code CLI session runs.
//!
//! It listens on 127.0.0.1 on a random port, only during a session, and refuses any request
//! that lacks the session's random bearer token or whose `Host` is not exactly this address
//! (so a web page in a browser cannot reach it through DNS rebinding).
//!
//! `GET /tools` lists the tools; `POST /call` with `{"name", "input"}` runs one.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::tools::ToolOutput;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// What the API serves. The real one is a session's tool host.
#[async_trait]
pub trait ToolBackend: Send + Sync {
    fn list(&self) -> Value;
    async fn call(&self, name: &str, input: &Value) -> ToolOutput;
}

/// A running API. Dropping it (or calling `stop`) closes it.
pub struct LocalApi {
    pub port: u16,
    pub token: String,
    task: JoinHandle<()>,
}

impl LocalApi {
    pub async fn start(backend: Arc<dyn ToolBackend>) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let expected = Arc::new((token.clone(), port));
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let backend = Arc::clone(&backend);
                let expected = Arc::clone(&expected);
                tokio::spawn(async move {
                    let _ = serve(stream, backend.as_ref(), &expected.0, expected.1).await;
                });
            }
        });
        Ok(Self { port, token, task })
    }

    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for LocalApi {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

async fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    if length > MAX_BODY_BYTES {
        return None;
    }
    let mut body = buffer[end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

/// Compares in constant time, so the token cannot be guessed byte by byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

async fn respond(stream: &mut TcpStream, status: u16, body: &Value) -> std::io::Result<()> {
    let text = body.to_string();
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Bad Request",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

async fn serve(
    mut stream: TcpStream,
    backend: &dyn ToolBackend,
    token: &str,
    port: u16,
) -> std::io::Result<()> {
    let Some(request) = read_request(&mut stream).await else {
        return respond(&mut stream, 400, &json!({ "error": "bad request" })).await;
    };
    let host_ok = matches!(request.header("host"), Some(host)
        if host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"));
    if !host_ok {
        return respond(&mut stream, 403, &json!({ "error": "wrong host" })).await;
    }
    let authorized = request
        .header("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|given| same(given, token));
    if !authorized {
        return respond(&mut stream, 401, &json!({ "error": "unauthorized" })).await;
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/tools") => respond(&mut stream, 200, &backend.list()).await,
        ("POST", "/call") => {
            let call: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            let Some(name) = call.get("name").and_then(Value::as_str) else {
                return respond(&mut stream, 400, &json!({ "error": "name missing" })).await;
            };
            let output = backend
                .call(name, call.get("input").unwrap_or(&Value::Null))
                .await;
            respond(
                &mut stream,
                200,
                &json!({ "text": output.text, "isError": output.is_error }),
            )
            .await
        }
        _ => respond(&mut stream, 404, &json!({ "error": "not found" })).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;

    #[async_trait]
    impl ToolBackend for Echo {
        fn list(&self) -> Value {
            json!([{ "name": "site_info" }])
        }
        async fn call(&self, name: &str, _input: &Value) -> ToolOutput {
            ToolOutput {
                text: format!("ran {name}"),
                is_error: false,
            }
        }
    }

    async fn send(
        port: u16,
        host: &str,
        token: Option<&str>,
        method: &str,
        path: &str,
        body: &str,
    ) -> Option<u16> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let auth = token
            .map(|token| format!("Authorization: Bearer {token}\r\n"))
            .unwrap_or_default();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{auth}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await.ok()?;
        response.split(' ').nth(1)?.parse().ok()
    }

    #[tokio::test]
    async fn needs_the_token_and_the_right_host_and_closes_when_the_session_ends() {
        let api = LocalApi::start(Arc::new(Echo)).await.expect("start");
        let port = api.port;
        let host = format!("127.0.0.1:{port}");
        let call = r#"{"name":"site_info","input":{}}"#;

        assert_eq!(
            send(port, &host, Some(&api.token), "POST", "/call", call).await,
            Some(200)
        );
        assert_eq!(
            send(port, &host, Some(&api.token), "GET", "/tools", "").await,
            Some(200)
        );
        assert_eq!(
            send(port, &host, None, "POST", "/call", call).await,
            Some(401),
            "no token"
        );
        assert_eq!(
            send(port, &host, Some("wrong"), "POST", "/call", call).await,
            Some(401),
            "wrong token"
        );
        assert_eq!(
            send(
                port,
                "evil.example:80",
                Some(&api.token),
                "POST",
                "/call",
                call
            )
            .await,
            Some(403),
            "DNS rebinding: wrong Host"
        );
        assert_eq!(
            send(port, "127.0.0.1:1", Some(&api.token), "POST", "/call", call).await,
            Some(403),
            "another port"
        );

        drop(api);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(
            send(port, &host, Some("x"), "GET", "/tools", "").await,
            None,
            "closed after the session"
        );
    }
}
