//! Tools from [Model Context Protocol](https://modelcontextprotocol.io)
//! servers, through the official `rmcp` SDK (feature `mcp`).
//!
//! An [`McpToolset`] connects to one server and offers its tools to an
//! [`LlmAgent`](crate::agent::LlmAgent):
//!
//! ```no_run
//! use adkit::mcp::{McpToolset, StdioServer};
//! use adkit::prelude::*;
//!
//! # fn demo(model: Gemini) -> adkit::Result<()> {
//! let files = McpToolset::stdio(
//!     StdioServer::new("npx").args(["-y", "@modelcontextprotocol/server-filesystem", "/tmp"]),
//! )
//! .tool_filter(["read_file", "list_directory"]);
//!
//! let agent = LlmAgent::builder("assistant")
//!     .model(model)
//!     .toolset(files)
//!     .build()?;
//! # Ok(())
//! # }
//! ```
//!
//! The toolset connects on first use and lists the server's tools before
//! each model call, as ADK does, so tools the server adds or removes take
//! effect on the next call. If the connection fails, the next use connects
//! again.
//!
//! **Security.** A stdio server is a program run with your privileges; only
//! run servers you trust. It gets a small set of environment variables
//! (`PATH`, `HOME` and similar), not your whole environment: pass secrets
//! with [`StdioServer::env`]. Tool descriptions and results come from the
//! server and reach the model unchanged.
//!
//! Not supported yet: MCP resources, prompts, sampling, elicitation, OAuth
//! sign-in for HTTP servers, and progress notifications.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::lock::Mutex;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::IntoTransport;
use serde_json::Value;

use crate::model::FunctionDeclaration;
use crate::tool::{Tool, ToolContext, Toolset};
use crate::types::JsonObject;
use crate::{Error, Result};

type Client = RunningService<RoleClient, ()>;

/// Environment variables a stdio server inherits by default; the same lists
/// the official TypeScript and Python MCP SDKs use.
#[cfg(windows)]
const INHERITED_ENV: &[&str] = &[
    "APPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "USERNAME",
    "USERPROFILE",
    "PROGRAMFILES",
];
#[cfg(not(windows))]
const INHERITED_ENV: &[&str] = &["HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER"];

/// A server run as a child process that speaks MCP over stdin and stdout.
///
/// Its stderr goes to this process's stderr. `Debug` output shows the names
/// of the environment variables set, not their values, which often hold
/// credentials.
#[derive(Clone)]
pub struct StdioServer {
    program: OsString,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    inherit: Vec<OsString>,
    cwd: Option<PathBuf>,
}

impl fmt::Debug for StdioServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StdioServer")
            .field("program", &self.program)
            .field("args", &self.args)
            .field(
                "env",
                &self.env.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            )
            .field("inherit", &self.inherit)
            .field("cwd", &self.cwd)
            .finish()
    }
}

impl StdioServer {
    /// A server started with `program` (looked up in `PATH`).
    pub fn new(program: impl Into<OsString>) -> Self {
        StdioServer {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            inherit: Vec::new(),
            cwd: None,
        }
    }

    /// Adds command-line arguments.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets an environment variable for the server.
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Passes this process's value of `key`, if set, to the server, in
    /// addition to the variables inherited by default.
    pub fn inherit_env(mut self, key: impl Into<OsString>) -> Self {
        self.inherit.push(key.into());
        self
    }

    /// Sets the server's working directory.
    pub fn current_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    fn command(&self) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.program);
        cmd.args(&self.args).env_clear();
        let inherited = INHERITED_ENV.iter().map(OsString::from);
        for key in inherited.chain(self.inherit.iter().cloned()) {
            if let Some(value) = std::env::var_os(&key) {
                cmd.env(key, value);
            }
        }
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        if let Some(dir) = &self.cwd {
            cmd.current_dir(dir);
        }
        cmd
    }
}

/// A server reached over MCP's streamable HTTP transport.
#[derive(Clone)]
pub struct HttpServer {
    url: String,
    bearer_token: Option<String>,
}

impl fmt::Debug for HttpServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpServer")
            .field("url", &self.url)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl HttpServer {
    /// A server at `url`, e.g. `https://example.com/mcp`.
    pub fn new(url: impl Into<String>) -> Self {
        HttpServer {
            url: url.into(),
            bearer_token: None,
        }
    }

    /// Sends `Authorization: Bearer <token>` with every request.
    pub fn bearer_token(mut self, token: impl Into<String>) -> Self {
        self.bearer_token = Some(token.into());
        self
    }
}

enum Connector {
    Stdio(StdioServer),
    Http(HttpServer),
    /// Connected with [`McpToolset::connect`]; cannot reconnect.
    Given,
}

struct Inner {
    connector: Connector,
    filter: Option<HashSet<String>>,
    prefix: String,
    client: Mutex<Option<Arc<Client>>>,
}

/// The tools of one MCP server, as a [`Toolset`].
///
/// Cloning is cheap and shares the connection.
#[derive(Clone)]
pub struct McpToolset {
    inner: Arc<Inner>,
}

impl fmt::Debug for McpToolset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match &self.inner.connector {
            Connector::Stdio(s) => format!("stdio {:?}", s.program),
            Connector::Http(h) => format!("http {}", h.url),
            Connector::Given => "transport".into(),
        };
        f.debug_struct("McpToolset")
            .field("server", &kind)
            .field("prefix", &self.inner.prefix)
            .finish_non_exhaustive()
    }
}

impl McpToolset {
    fn with(connector: Connector, client: Option<Client>) -> Self {
        McpToolset {
            inner: Arc::new(Inner {
                connector,
                filter: None,
                prefix: String::new(),
                client: Mutex::new(client.map(Arc::new)),
            }),
        }
    }

    /// The tools of a server started as a child process. The process starts
    /// on first use.
    pub fn stdio(server: StdioServer) -> Self {
        Self::with(Connector::Stdio(server), None)
    }

    /// The tools of a server reached over streamable HTTP. The connection is
    /// made on first use.
    pub fn http(server: HttpServer) -> Self {
        Self::with(Connector::Http(server), None)
    }

    /// Connects now over any `rmcp` transport (for example an in-process
    /// pipe). Such a toolset cannot reconnect if the connection ends.
    pub async fn connect<T, E, A>(transport: T) -> Result<Self>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let client = ().serve(transport).await.map_err(Error::other)?;
        Ok(Self::with(Connector::Given, Some(client)))
    }

    /// Offers only the tools with these names (as the server names them).
    pub fn tool_filter<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.inner_mut().filter = Some(names.into_iter().map(Into::into).collect());
        self
    }

    /// Prefixes the tool names the model sees, e.g. `"fs_"`, to avoid
    /// clashes between servers.
    pub fn tool_name_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.inner_mut().prefix = prefix.into();
        self
    }

    fn inner_mut(&mut self) -> &mut Inner {
        Arc::get_mut(&mut self.inner).expect("configure the toolset before cloning it")
    }

    /// Lists the server's tools (after filtering), connecting if needed.
    pub async fn list_tools(&self) -> Result<Vec<Arc<dyn Tool>>> {
        let client = self.inner.client().await?;
        let listed = match client.list_all_tools().await {
            Ok(tools) => tools,
            Err(e) => {
                self.inner.forget(&client).await;
                return Err(Error::other(e));
            }
        };
        let mut tools: Vec<Arc<dyn Tool>> = Vec::with_capacity(listed.len());
        for t in listed {
            if self
                .inner
                .filter
                .as_ref()
                .is_some_and(|f| !f.contains(t.name.as_ref()))
            {
                continue;
            }
            let name = model_name(&self.inner.prefix, &t.name)?;
            let schema = Value::Object((*t.input_schema).clone());
            tools.push(Arc::new(McpTool {
                inner: self.inner.clone(),
                declaration: FunctionDeclaration::new(
                    name,
                    t.description.as_deref().unwrap_or_default(),
                )
                .with_parameters(schema),
                remote_name: t.name.into_owned(),
            }));
        }
        Ok(tools)
    }

    /// Closes the connection (and stops a stdio server). The next use
    /// connects again, unless the toolset was made with
    /// [`connect`](Self::connect).
    pub async fn close(&self) {
        let client = self.inner.client.lock().await.take();
        if let Some(client) = client.and_then(|c| Arc::try_unwrap(c).ok()) {
            let _ = client.cancel().await;
        }
    }
}

impl Inner {
    async fn client(&self) -> Result<Arc<Client>> {
        let mut slot = self.client.lock().await;
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let client = match &self.connector {
            Connector::Stdio(server) => {
                let transport =
                    rmcp::transport::TokioChildProcess::new(server.command()).map_err(|e| {
                        Error::Configuration(format!(
                            "cannot start MCP server {:?}: {e}",
                            server.program
                        ))
                    })?;
                ().serve(transport).await.map_err(Error::other)?
            }
            Connector::Http(server) => {
                use rmcp::transport::StreamableHttpClientTransport;
                use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
                let mut config = StreamableHttpClientTransportConfig::with_uri(server.url.as_str());
                config.auth_header = server.bearer_token.clone();
                ().serve(StreamableHttpClientTransport::from_config(config))
                    .await
                    .map_err(Error::other)?
            }
            Connector::Given => {
                return Err(Error::Configuration(
                    "the MCP connection has ended and this toolset cannot reconnect".into(),
                ));
            }
        };
        let client = Arc::new(client);
        *slot = Some(client.clone());
        Ok(client)
    }

    /// Drops `client` after a failure so the next use reconnects.
    async fn forget(&self, client: &Arc<Client>) {
        let mut slot = self.client.lock().await;
        if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, client)) && client.is_closed() {
            *slot = None;
        }
    }
}

impl Toolset for McpToolset {
    fn tools<'a>(&'a self, _ctx: &'a ToolContext) -> BoxFuture<'a, Result<Vec<Arc<dyn Tool>>>> {
        Box::pin(self.list_tools())
    }
}

/// The name the model sees: `prefix` plus the server's name, with characters
/// outside `a-z A-Z 0-9 _ -` replaced by `_`.
fn model_name(prefix: &str, remote: &str) -> Result<String> {
    let mut name: String = format!("{prefix}{remote}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        name.insert(0, '_');
    }
    crate::tool::validate_function_name(&name)?;
    Ok(name)
}

struct McpTool {
    inner: Arc<Inner>,
    declaration: FunctionDeclaration,
    remote_name: String,
}

impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.declaration.name
    }

    fn declaration(&self) -> FunctionDeclaration {
        self.declaration.clone()
    }

    fn run(&self, _ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            let client = self.inner.client().await?;
            let params = CallToolRequestParams::new(self.remote_name.clone()).with_arguments(args);
            match client.call_tool(params).await {
                Ok(result) => tool_result(result),
                Err(e) => {
                    self.inner.forget(&client).await;
                    Err(Error::other(e))
                }
            }
        })
    }
}

/// Maps an MCP result to a tool result: the result object (`content`, and
/// `structuredContent` when given), or an error with the result's text when
/// the server flags it with `isError`.
fn tool_result(result: CallToolResult) -> Result<Value> {
    if result.is_error == Some(true) {
        let text: Vec<String> = result
            .content
            .iter()
            .filter_map(|c| serde_json::to_value(c).ok())
            .filter_map(|v| v.get("text").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let message = if text.is_empty() {
            "the MCP tool failed".to_owned()
        } else {
            text.join("\n")
        };
        return Err(Error::other(McpToolError(message)));
    }
    let mut value = serde_json::to_value(&result)?;
    if let Some(obj) = value.as_object_mut() {
        obj.remove("resultType");
        obj.remove("_meta");
        obj.remove("isError");
    }
    Ok(value)
}

#[derive(Debug)]
struct McpToolError(String);

impl fmt::Display for McpToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for McpToolError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_environment_values() {
        let server = StdioServer::new("server").env("API_TOKEN", "s3cret-value");
        let debug = format!("{server:?}");
        assert!(debug.contains("API_TOKEN"), "{debug}");
        assert!(!debug.contains("s3cret-value"), "{debug}");
    }

    #[test]
    fn model_names_are_sanitized() {
        assert_eq!(model_name("", "read_file").unwrap(), "read_file");
        assert_eq!(model_name("fs_", "files.read").unwrap(), "fs_files_read");
        assert_eq!(model_name("", "2fa").unwrap(), "_2fa");
        assert!(model_name("", &"a".repeat(65)).is_err());
    }

    #[test]
    fn stdio_env_is_allowlisted() {
        let cmd = StdioServer::new("srv")
            .env("TOKEN", "t")
            .inherit_env("ADKIT_TEST_UNSET_VAR")
            .command();
        let envs: Vec<_> = cmd.as_std().get_envs().collect();
        assert!(envs.iter().any(|(k, v)| *k == "TOKEN" && v.is_some()));
        // Nothing outside the allowlist and the explicit variables is passed.
        for (k, _) in &envs {
            let k = k.to_string_lossy();
            assert!(
                k == "TOKEN" || INHERITED_ENV.iter().any(|i| i.eq_ignore_ascii_case(&k)),
                "{k}"
            );
        }
    }

    #[test]
    fn http_debug_redacts_token() {
        let s = format!("{:?}", HttpServer::new("http://x").bearer_token("sekrit"));
        assert!(!s.contains("sekrit"), "{s}");
    }
}
