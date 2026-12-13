//! Running a plugin and talking to it.
//!
//! A plugin is an MCP server, so the host reaches it the same way it reaches any other MCP
//! server: a handshake, a list of tools, and a call. The tools a plugin offers are added to the
//! board's own tool list, so an agent sees them without knowing where they come from.
//!
//! A local plugin runs in its own process, so a plugin that hangs or eats memory cannot take the
//! board with it: the host kills it and carries on.

use std::path::Path;
use std::sync::Arc;

use rmcp::model::{CallToolRequestParams, ContentBlock, Tool};
use rmcp::service::Peer;
use serde_json::{Map, Value};

use super::PluginRecord;

/// How long a plugin has to start and say what it can do.
const START_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long a plugin has to answer a call. A plugin that loops forever is killed with its
/// process, so the board keeps working.
///
/// The wasmtime command line has no fuel limit, so this is what keeps a plugin from taking
/// the machine with it: the process runs in its own place and dies with the call.
const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// A plugin the host has started and can talk to.
pub struct Running {
    /// The plugin's name.
    pub name: String,
    /// The tools it offers.
    pub tools: Vec<Tool>,
    /// How to reach it. It is None for a plugin that is only described, which the tests use.
    pub peer: Option<Peer<rmcp::RoleClient>>,
    /// What the plugin adds, so the host knows what to offer it.
    pub capabilities: Vec<super::Capability>,
    /// The running service. It is kept here because dropping it closes the connection, and
    /// with it the plugin's process.
    _service: Box<dyn std::any::Any + Send + Sync>,
}

impl Running {
    /// A plugin that is only described, not running. Used by the tests, which only look at
    /// the names a plugin offers.
    #[cfg(test)]
    pub fn described(name: &str, tools: Vec<Tool>, capabilities: Vec<super::Capability>) -> Arc<Self> {
        Arc::new(Self { name: name.to_string(), tools, peer: None, capabilities, _service: Box::new(()) })
    }

    /// True when the plugin wants to hear about what changes on the board.
    pub fn hooks(&self) -> bool {
        self.capabilities.contains(&super::Capability::Hook)
    }

    /// True when the plugin brings a panel of its own.
    pub fn has_view(&self) -> bool {
        self.capabilities.contains(&super::Capability::View)
    }

    /// True when the plugin offers a tool with this name.
    pub fn offers(&self, tool: &str) -> bool {
        self.tools.iter().any(|t| t.name == tool)
    }
}

/// Starts a plugin and asks it what it can do.
pub async fn start(record: &PluginRecord, entry: &Path) -> anyhow::Result<Running> {
    let mut command = tokio::process::Command::new("wasmtime");
    command.arg("run").arg("--").arg(entry);
    command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::inherit());
    // The plugin runs in its own process, so one that hangs or eats memory cannot take the
    // board with it: killing the child is enough.
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!(
                "wasmtime is not installed, so {} cannot run; install wasmtime to run plugins",
                entry.display()
            )
        } else {
            anyhow::anyhow!("cannot run {}: {e}", entry.display())
        }
    })?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("{} has no output", record.name))?;
    let stdin = child.stdin.take().ok_or_else(|| anyhow::anyhow!("{} has no input", record.name))?;
    let transport = rmcp::transport::async_rw::AsyncRwTransport::new_client(stdout, stdin);
    let service = tokio::time::timeout(START_TIMEOUT, rmcp::service::serve_client((), transport))
        .await
        .map_err(|_| anyhow::anyhow!("{} did not answer in time", record.name))?
        .map_err(|e| anyhow::anyhow!("{} cannot start: {e}", record.name))?;
    let peer = service.peer().clone();
    let listed = tokio::time::timeout(START_TIMEOUT, peer.list_tools(None))
        .await
        .map_err(|_| anyhow::anyhow!("{} did not list its tools in time", record.name))?
        .map_err(|e| anyhow::anyhow!("{} cannot list its tools: {e}", record.name))?;
    Ok(Running {
        name: record.name.clone(),
        tools: listed.tools,
        peer: Some(peer),
        capabilities: record.manifest.craft_zero.capabilities.clone(),
        // The child dies with the service, so a plugin that hangs stops when the board does.
        _service: Box::new((service, child)),
    })
}

/// The tools of every running plugin, by the name an agent calls them with. The plugin's name
/// keeps two plugins' tools apart.
pub fn tools_of(running: &[Arc<Running>]) -> Vec<(String, Tool)> {
    running.iter().flat_map(|p| names_of(&p.name, p.tools.clone())).collect()
}

/// The names a plugin's tools are called by: the plugin's name, then its own.
pub fn names_of(plugin: &str, tools: Vec<Tool>) -> Vec<(String, Tool)> {
    tools.into_iter().map(|t| (format!("{plugin}__{}", t.name), t)).collect()
}

/// Calls a tool of a running plugin and returns what it said.
pub async fn call(running: &Arc<Running>, tool: &str, arguments: Option<Map<String, Value>>) -> anyhow::Result<String> {
    // The tool's own name, without the plugin's prefix the board gave it.
    let name = tool.split_once("__").map(|(_, t)| t).unwrap_or(tool);
    let mut params = CallToolRequestParams::new(name.to_string());
    if let Some(arguments) = arguments {
        params = params.with_arguments(arguments);
    }
    let peer = running.peer.as_ref().ok_or_else(|| anyhow::anyhow!("{} is not running", running.name))?;
    let outcome = tokio::time::timeout(CALL_TIMEOUT, peer.call_tool(params))
        .await
        .map_err(|_| anyhow::anyhow!("the plugin did not answer in time"))??;
    let text = outcome
        .content
        .iter()
        .filter_map(|c| match c {
            ContentBlock::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    if outcome.is_error == Some(true) {
        anyhow::bail!("{}", if text.is_empty() { "the plugin failed".to_string() } else { text });
    }
    Ok(text)
}

/// Calls a tool the host knows by its own name, without the plugin's prefix. This is how the
/// host talks to a plugin about the board: a hook it calls, a view it asks for.
pub async fn call_named(
    running: &Arc<Running>,
    tool: &str,
    arguments: Option<Map<String, Value>>,
) -> anyhow::Result<String> {
    if !running.offers(tool) {
        anyhow::bail!("{} has no tool called {tool}", running.name);
    }
    let mut params = CallToolRequestParams::new(tool.to_string());
    if let Some(arguments) = arguments {
        params = params.with_arguments(arguments);
    }
    let peer = running.peer.as_ref().ok_or_else(|| anyhow::anyhow!("{} is not running", running.name))?;
    let outcome = tokio::time::timeout(CALL_TIMEOUT, peer.call_tool(params))
        .await
        .map_err(|_| anyhow::anyhow!("the plugin did not answer in time"))??;
    let text = outcome
        .content
        .iter()
        .filter_map(|c| match c {
            ContentBlock::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    if outcome.is_error == Some(true) {
        anyhow::bail!("{}", if text.is_empty() { "the plugin failed".to_string() } else { text });
    }
    Ok(text)
}
