//! FleetPress MCP bridge sidecar (Phase 8.3).
//!
//! The Claude Code CLI starts this program as an MCP server over stdio. It exposes the tools
//! of the current FleetPress AI session and forwards each call to the app's local tool API
//! (`127.0.0.1`, port and per-session token given in `FLEETPRESS_TOOL_PORT` and
//! `FLEETPRESS_TOOL_TOKEN`). It holds no secrets and does nothing on its own: the app decides
//! what every call may do.

use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeResult, ListToolsResult, PaginatedRequestParams, ServerCapabilities, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::stdio;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Map, Value, json};

/// Where the app's local tool API is, for this session.
#[derive(Clone)]
struct Bridge {
    base: String,
    token: String,
    http: reqwest::Client,
    tools: Arc<Vec<Tool>>,
}

impl Bridge {
    fn from_env() -> Result<Self, String> {
        let port: u16 = std::env::var("FLEETPRESS_TOOL_PORT")
            .ok()
            .and_then(|port| port.parse().ok())
            .ok_or("FLEETPRESS_TOOL_PORT is not set")?;
        let token = std::env::var("FLEETPRESS_TOOL_TOKEN")
            .ok()
            .filter(|token| !token.is_empty())
            .ok_or("FLEETPRESS_TOOL_TOKEN is not set")?;
        Ok(Self {
            base: format!("http://127.0.0.1:{port}"),
            token,
            http: reqwest::Client::new(),
            tools: Arc::new(Vec::new()),
        })
    }

    async fn load_tools(mut self) -> Result<Self, String> {
        let list: Value = self
            .http
            .get(format!("{}/tools", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|error| format!("cannot reach FleetPress: {error}"))?
            .json()
            .await
            .map_err(|error| format!("FleetPress sent an unexpected tool list: {error}"))?;
        let tools = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tool| {
                let name = tool.get("name")?.as_str()?.to_owned();
                let description = tool
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let schema: Map<String, Value> = tool.get("inputSchema")?.as_object()?.clone();
                Some(Tool::new(name, description, Arc::new(schema)))
            })
            .collect();
        self.tools = Arc::new(tools);
        Ok(self)
    }

    async fn call(&self, name: &str, input: Value) -> (String, bool) {
        let response = self
            .http
            .post(format!("{}/call", self.base))
            .bearer_auth(&self.token)
            .json(&json!({ "name": name, "input": input }))
            .send()
            .await;
        match response {
            Ok(response) => match response.json::<Value>().await {
                Ok(body) => (
                    body.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    body.get("isError").and_then(Value::as_bool).unwrap_or(true),
                ),
                Err(error) => (
                    format!("FleetPress sent an unexpected answer: {error}"),
                    true,
                ),
            },
            Err(error) => (format!("FleetPress is not reachable: {error}"), true),
        }
    }
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> InitializeResult {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("fleetpress", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.as_ref().clone()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let input = Value::Object(request.arguments.unwrap_or_default());
        let (text, is_error) = self.call(&request.name, input).await;
        let content = vec![ContentBlock::text(text)];
        Ok(if is_error {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        }
        .into())
    }
}

#[tokio::main]
async fn main() {
    let bridge = match Bridge::from_env() {
        Ok(bridge) => bridge,
        Err(error) => {
            eprintln!("fleetpress-mcp: {error}. It is started by FleetPress during an AI session.");
            std::process::exit(2);
        }
    };
    let bridge = match bridge.load_tools().await {
        Ok(bridge) => bridge,
        Err(error) => {
            eprintln!("fleetpress-mcp: {error}");
            std::process::exit(1);
        }
    };
    match bridge.serve(stdio()).await {
        Ok(service) => {
            let _ = service.waiting().await;
        }
        Err(error) => {
            eprintln!("fleetpress-mcp: {error}");
            std::process::exit(1);
        }
    }
}
