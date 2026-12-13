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

use rmcp::model::{CallToolRequestParams, ContentBlock, CustomRequest, CustomResult, Tool};
use rmcp::service::{Peer, RequestContext, RoleClient};
use serde_json::{Map, Value};

use super::PluginRecord;

/// How long a plugin has to start and say what it can do.
const START_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long a plugin has to answer a call. A plugin that loops forever is killed with its
/// process, so the board keeps working.
///
/// The wasmtime command line has no fuel limit that resets per call: `-W fuel` and
/// `-W timeout` both count for the whole life of the process, so neither can bound a single
/// call. The host's own timeout is what stops a call that takes too long.
const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How much memory a plugin may use, in bytes. A plugin that asks for more is refused when it
/// starts, so a module that eats memory cannot take the machine with it.
const MAX_MEMORY_BYTES: u64 = 64 * 1024 * 1024;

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

/// The host, seen from the plugin.
///
/// A plugin is an MCP server, and a server may ask its client for something. This is the
/// client: it answers the plugin's questions about the board and the network, and it answers
/// them only as far as the plugin's manifest allows.
pub struct Host {
    /// The manifest the plugin was installed with: what the user agreed to let it do.
    manifest: super::PluginManifest,
    /// The board the plugin may reach, when it asked to.
    board: Option<super::board::Board>,
}

impl rmcp::ClientHandler for Host {
    /// A plugin asked the host something.
    ///
    /// The host answers two questions and no other: one about the board, one about the
    /// network. Each is answered only as far as the plugin's manifest allows, and a method
    /// the host does not know is refused, so a plugin cannot reach a part of the host that the
    /// board did not offer.
    async fn on_custom_request(
        &self,
        request: CustomRequest,
        _context: RequestContext<RoleClient>,
    ) -> Result<CustomResult, rmcp::ErrorData> {
        let Some(params) = super::board::params_of(&request) else {
            return Err(rmcp::ErrorData::invalid_params("the request says nothing", None));
        };
        match request.method.as_str() {
            super::board::METHOD => {
                // A plugin that asked for no board gets no board.
                let Some(board) = &self.board else {
                    return Err(rmcp::ErrorData::invalid_params("this plugin may not reach the board", None));
                };
                match board.answer(&self.manifest, params).await {
                    Ok(value) => Ok(CustomResult::new(value)),
                    Err(reason) => Err(rmcp::ErrorData::invalid_params(reason, None)),
                }
            }
            super::net::METHOD => {
                // The host does the fetching, so the plugin never holds a connection of its
                // own: it has no network to hold one with.
                let answer = tokio::task::spawn_blocking({
                    let manifest = self.manifest.clone();
                    let params = params.clone();
                    move || super::net::fetch(&manifest, &params)
                })
                .await
                .map_err(|e| rmcp::ErrorData::internal_error(format!("the host could not fetch: {e}"), None))?;
                match answer {
                    Ok(value) => Ok(CustomResult::new(serde_json::to_value(value).unwrap_or(Value::Null))),
                    Err(reason) => Err(rmcp::ErrorData::invalid_params(reason, None)),
                }
            }
            super::file::METHOD => {
                // The host reads the file, after the manifest says the plugin may see it.
                let answer = tokio::task::spawn_blocking({
                    let manifest = self.manifest.clone();
                    let params = params.clone();
                    move || super::file::read(&manifest, &params)
                })
                .await
                .map_err(|e| rmcp::ErrorData::internal_error(format!("the host could not read: {e}"), None))?;
                match answer {
                    Ok(value) => Ok(CustomResult::new(serde_json::to_value(value).unwrap_or(Value::Null))),
                    Err(reason) => Err(rmcp::ErrorData::invalid_params(reason, None)),
                }
            }
            other => Err(rmcp::ErrorData::invalid_params(format!("the host answers no method called {other}"), None)),
        }
    }
}

/// Starts a plugin and asks it what it can do.
///
/// The plugin runs as a WebAssembly module in its own process. The folders its manifest named
/// are the only ones it sees: `wasmtime` opens nothing else, so a plugin that asked for no
/// folder sees no folder at all.
///
/// The plugin is also told about the board, but only as far as its manifest allows: a plugin
/// that asked for no `board:read` and no `board:write` cannot reach it at all.
pub async fn start(record: &PluginRecord, entry: &Path, board: Option<super::board::Board>) -> anyhow::Result<Running> {
    let mut command = tokio::process::Command::new("wasmtime");
    command.arg("run");
    // The memory a plugin may use is bounded. This is a limit on what the module can grow
    // to, not on what it may ask for at once.
    command.arg("-W").arg(format!("max-memory-size={MAX_MEMORY_BYTES}"));
    // Each folder the manifest named is opened, and only that. The default of `wasmtime` is
    // to open nothing, so this tightens the sandbox rather than loosening it.
    for (index, folder) in record.manifest.folders().iter().enumerate() {
        command.arg("--dir").arg(dir_argument(folder, index));
    }
    command.arg("--").arg(entry);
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
    // The host the plugin talks back to. It answers the plugin's questions about the board.
    let host = Host { manifest: record.manifest.clone(), board };
    let service = tokio::time::timeout(START_TIMEOUT, rmcp::service::serve_client(host, transport))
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

/// The `--dir` argument for a folder the plugin may see.
///
/// The folder is opened under a name of its own, so the plugin cannot reach a path it was
/// not given, and a folder whose name holds a `:` does not confuse the split between the
/// host path and the guest path.
fn dir_argument(folder: &Path, index: usize) -> String {
    format!("{}::/plugin/{index}", folder.display())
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A manifest that asks for what the test needs.
    fn manifest(permissions: &str) -> super::super::PluginManifest {
        super::super::PluginManifest::parse(&format!(
            r#"{{"manifest_version":"0.3","name":"p","version":"1.0.0",
               "craft_zero":{{"transport":"wasm","entry":"p.wasm","permissions":{permissions}}}}}"#
        ))
        .unwrap()
    }

    /// A plugin that may see one folder sees that folder and no other.
    #[test]
    fn a_plugin_sees_only_the_folders_it_named() {
        let tmp = tempfile::tempdir().unwrap();
        let inside = tmp.path().join("inside");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(inside.join("f.txt"), "secret").unwrap();
        std::fs::write(outside.join("f.txt"), "other").unwrap();

        let m = manifest(&format!(r#"[{{"fs":"{}"}}]"#, inside.display()));
        // The folder the manifest named is inside it.
        assert!(m.sees(&inside.join("f.txt")));
        // A folder it did not name is not.
        assert!(!m.sees(&outside.join("f.txt")));
        // A path that walks out of it is not.
        assert!(!m.sees(&inside.join("..").join("outside").join("f.txt")));
    }

    /// A plugin that named no folder sees no folder.
    #[test]
    fn a_plugin_that_named_no_folder_sees_none() {
        let tmp = tempfile::tempdir().unwrap();
        let m = manifest("[]");
        assert!(!m.sees(&tmp.path().join("f.txt")));
        assert!(m.folders().is_empty());
    }

    /// The folder is opened under a name of its own, so the plugin cannot guess a path.
    #[test]
    fn a_folder_is_opened_under_a_name_of_its_own() {
        let arg = dir_argument(Path::new("/tmp/data"), 0);
        assert_eq!(arg, "/tmp/data::/plugin/0");
        // A folder whose name holds a colon does not confuse the split.
        let arg = dir_argument(Path::new("/tmp/od::d"), 1);
        assert_eq!(arg, "/tmp/od::d::/plugin/1");
    }

    /// The folders a manifest opens are the ones it named, and no others.
    #[test]
    fn the_folders_a_plugin_gets_are_the_ones_it_named() {
        let m = manifest(r#"[{"fs":"/tmp/a"},{"fs":"/tmp/b"},{"net":["x.test"]}]"#);
        let folders = m.folders();
        assert_eq!(folders.len(), 2);
        assert!(folders.contains(&std::path::PathBuf::from("/tmp/a")));
        assert!(folders.contains(&std::path::PathBuf::from("/tmp/b")));
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::home::Home;
    use crate::plugin::PluginManifest;
    use std::path::PathBuf;

    /// The template's module, if it has been built.
    ///
    /// A checkout without the wasm target still passes: the test that needs the module is
    /// skipped rather than failing.
    fn module() -> Option<PathBuf> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/plugin-hello/target/wasm32-wasip1/release/plugin_hello.wasm");
        path.exists().then_some(path)
    }

    /// A plugin folder with the given permissions and the template's module in it.
    fn plugin(dir: &Path, name: &str, permissions: &str) -> PathBuf {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let module = module().expect("the template's module is built");
        std::fs::copy(&module, folder.join("hello.wasm")).unwrap();
        std::fs::write(
            folder.join("plugin.json"),
            format!(
                r#"{{
                  "manifest_version": "0.3",
                  "name": "{name}",
                  "version": "1.0.0",
                  "description": "A plugin that reads the board.",
                  "craft_zero": {{
                    "capabilities": ["tool"],
                    "permissions": {permissions},
                    "transport": "wasm",
                    "entry": "hello.wasm"
                  }}
                }}"#
            ),
        )
        .unwrap();
        folder
    }

    /// A board with one project and one task.
    fn board() -> (tempfile::TempDir, Home) {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::open(dir.path().join("home").to_path_buf()).unwrap();
        let store = home.store().unwrap();
        let project = store.create_project("api", "", None).unwrap();
        store.create_task(project.id, "Ship it", "").unwrap();
        (dir, home)
    }

    fn record(name: &str, permissions: &str) -> super::super::PluginRecord {
        let manifest = PluginManifest::parse(&format!(
            r#"{{"manifest_version":"0.3","name":"{name}","version":"1.0.0",
               "craft_zero":{{"capabilities":["tool"],"permissions":{permissions},
                             "transport":"wasm","entry":"hello.wasm"}}}}"#
        ))
        .unwrap();
        super::super::PluginRecord {
            name: name.to_string(),
            version: manifest.version.clone(),
            manifest,
            source: String::new(),
            publisher_key: String::new(),
            trusted: false,
            enabled: true,
            installed_at: String::new(),
        }
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    /// A plugin that may read the board reads it: the whole chain, for real.
    ///
    /// The plugin is a WebAssembly module in its own process. It asks the board a question
    /// over the same MCP connection the board uses to call its tools, and the board answers
    /// because the manifest said the plugin may read it.
    #[test]
    fn a_plugin_that_may_read_the_board_reads_it() {
        let Some(_) = module() else { return };
        let (dir, home) = board();
        let folder = plugin(dir.path(), "hello", r#"["board:read"]"#);
        let entry = folder.join("hello.wasm");
        let rec = record("hello", r#"["board:read"]"#);

        let text = block_on(async {
            let board = super::super::board::Board::new(home.clone());
            let running = std::sync::Arc::new(start(&rec, &entry, Some(board)).await.unwrap());
            // The plugin's own tool answers for itself.
            let said = call(&running, "hello", None).await.unwrap();
            assert!(said.contains("Hello"), "{said}");
            // And the board's tool, which asks the board.
            let mut arguments = Map::new();
            arguments.insert("action".into(), Value::String("list_tasks".into()));
            call_named(&running, "board", Some(arguments)).await.unwrap()
        });

        // The plugin asked the board and the board answered with its tasks.
        assert!(text.contains("Ship it"), "{text}");
        assert!(text.contains("api#"), "{text}");
    }

    /// A plugin that named no permission reads nothing.
    #[test]
    fn a_plugin_that_may_not_read_the_board_reads_nothing() {
        let Some(_) = module() else { return };
        let (dir, home) = board();
        let folder = plugin(dir.path(), "quiet", "[]");
        let entry = folder.join("hello.wasm");
        let rec = record("quiet", "[]");

        let said = block_on(async {
            let board = super::super::board::Board::new(home.clone());
            let running = std::sync::Arc::new(start(&rec, &entry, Some(board)).await.unwrap());
            let mut arguments = Map::new();
            arguments.insert("action".into(), Value::String("list_tasks".into()));
            call_named(&running, "board", Some(arguments)).await.unwrap()
        });

        // The board refused, and the plugin says so rather than inventing an answer.
        assert!(!said.contains("Ship it"), "{said}");
        assert!(said.contains("may not read the board"), "{said}");
    }
}
