//! `McpToolset` against a real in-process MCP server (rmcp's server side),
//! connected through an in-memory pipe.
#![cfg(feature = "mcp")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use adkit::mcp::McpToolset;
use adkit::prelude::*;
use adkit::testing::MockModel;
use adkit::tool::ToolContext;
use adkit::types::JsonObject;
use rmcp::ErrorData as McpError;
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool as McpTool,
};
use rmcp::service::{RequestContext, RoleServer, ServiceExt};
use serde_json::{Map, Value, json};

fn obj(v: Value) -> JsonObject {
    v.as_object().cloned().unwrap()
}

#[derive(Clone, Default)]
struct Calculator {
    calls: Arc<AtomicUsize>,
}

fn schema(v: Value) -> Arc<Map<String, Value>> {
    Arc::new(v.as_object().unwrap().clone())
}

impl ServerHandler for Calculator {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(vec![
            McpTool::new(
                "math.add",
                "Adds two integers",
                schema(json!({
                    "type": "object",
                    "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}},
                    "required": ["a", "b"]
                })),
            ),
            McpTool::new("fail", "Always fails", schema(json!({"type": "object"}))),
            McpTool::new("hidden", "Filtered out", schema(json!({"type": "object"}))),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let args = request.arguments.unwrap_or_default();
        let result = match request.name.as_ref() {
            "math.add" => {
                let sum = args["a"].as_i64().unwrap_or(0) + args["b"].as_i64().unwrap_or(0);
                CallToolResult::success(vec![ContentBlock::text(sum.to_string())])
            }
            _ => CallToolResult::error(vec![ContentBlock::text("division by zero")]),
        };
        Ok(result.into())
    }
}

/// A toolset connected to a fresh calculator server.
async fn toolset(server: Calculator) -> McpToolset {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let running = server.serve(server_io).await.expect("server starts");
        let _ = running.waiting().await;
    });
    McpToolset::connect(client_io)
        .await
        .expect("client connects")
}

#[tokio::test]
async fn lists_tools_with_filter_and_prefix() {
    let tools = toolset(Calculator::default())
        .await
        .tool_filter(["math.add", "fail"])
        .tool_name_prefix("calc_")
        .list_tools()
        .await
        .unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    assert_eq!(names, ["calc_math_add", "calc_fail"]);
    let decl = tools[0].declaration();
    assert_eq!(decl.description, "Adds two integers");
    assert_eq!(
        decl.parameters_json_schema.unwrap()["required"],
        json!(["a", "b"])
    );
}

#[tokio::test]
async fn agent_calls_mcp_tools_through_the_model_loop() {
    let server = Calculator::default();
    let calls = server.calls.clone();
    let mcp = toolset(server).await.tool_filter(["math.add", "fail"]);

    let model = MockModel::new("mock")
        .reply_function_call("math_add", obj(json!({"a": 2, "b": 40})))
        .reply_function_call("fail", obj(json!({})))
        .reply_text("2 + 40 = 42");
    let agent = LlmAgent::builder("calc")
        .model(model.clone())
        .toolset(mcp)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .auto_create_session(true)
        .build()
        .unwrap();
    let answer = runner.ask("u", "s", "What is 2 + 40?").await.unwrap();
    assert_eq!(answer, "2 + 40 = 42");
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    let requests = model.requests();
    // Every model call declares the server's tools.
    let declared: Vec<&str> = requests[0].tools.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(declared, ["math_add", "fail"]);
    // The first tool result reached the model as the MCP result object.
    let add = requests[1]
        .contents
        .iter()
        .flat_map(|c| c.function_responses())
        .next()
        .expect("function response");
    assert_eq!(add.name, "math_add");
    assert_eq!(add.response["content"][0]["text"], "42");
    // An `isError` result reaches the model as an error it can react to.
    let failed = requests[2]
        .contents
        .iter()
        .flat_map(|c| c.function_responses())
        .find(|r| r.name == "fail")
        .expect("failed response");
    assert_eq!(failed.response["error"], "division by zero");
}

#[tokio::test]
async fn name_clash_with_agent_tool_fails_the_run() {
    let mcp = toolset(Calculator::default()).await.tool_filter(["fail"]);
    let clash = FunctionTool::new(
        "fail",
        "local",
        |_: JsonObject, _ctx: ToolContext| async move { Ok(json!({})) },
    )
    .unwrap();
    let agent = LlmAgent::builder("calc")
        .model(MockModel::new("mock").reply_text("unused"))
        .tool(clash)
        .toolset(mcp)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .auto_create_session(true)
        .build()
        .unwrap();
    let err = runner.ask("u", "s", "hi").await.unwrap_err();
    assert!(err.to_string().contains("two tools named"), "{err}");
}

#[tokio::test]
async fn closed_connection_is_reported() {
    let mcp = toolset(Calculator::default()).await;
    mcp.close().await;
    let err = mcp.list_tools().await.err().expect("error after close");
    assert!(err.to_string().contains("cannot reconnect"), "{err}");
}
