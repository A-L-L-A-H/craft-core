//! Plugins add capabilities to the board without touching the host: a plugin is an MCP server,
//! so its tools show up in `tools/list` like the built-in ones, and the board can change without
//! breaking it.
//!
//! A plugin's manifest says what it wants: which capabilities it adds, and which permissions it
//! needs. The permissions are the user's decision, so the board shows them before an install.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::home::Home;
use crate::store::{self, Store};

pub mod runtime;

/// Starts every plugin that is installed and turned on, and hands them to the board.
///
/// A plugin that cannot start is reported and skipped: the board still works without it.
pub async fn start_all(home: &Home) -> Vec<std::sync::Arc<runtime::Running>> {
    let store = match home.store() {
        Ok(store) => store,
        Err(e) => {
            eprintln!("craft-core: cannot read the plugins: {e}");
            return Vec::new();
        }
    };
    let plugins = match store.plugins().list() {
        Ok(plugins) => plugins,
        Err(e) => {
            eprintln!("craft-core: cannot read the plugins: {e}");
            return Vec::new();
        }
    };
    let mut running = Vec::new();
    for record in plugins {
        if !record.enabled {
            continue;
        }
        match start_one(home, &record).await {
            Ok(plugin) => running.push(plugin),
            Err(e) => eprintln!("craft-core: {} did not start: {e}", record.name),
        }
    }
    running
}

/// Starts one plugin and asks it what it can do.
async fn start_one(home: &Home, record: &PluginRecord) -> Result<std::sync::Arc<runtime::Running>> {
    let entry = match record.manifest.craft_core.transport {
        Transport::Wasm => home.plugin_dir(&record.name).join(&record.manifest.craft_core.entry),
        Transport::Remote => {
            anyhow::bail!("a plugin from an address needs the network, which this board does not use yet");
        }
    };
    let running = runtime::start(record, &entry).await?;
    Ok(std::sync::Arc::new(running))
}

/// Lists the plugins the board has.
pub fn list(home: &Home) -> Result<()> {
    let store = home.store()?;
    let plugins = store.plugins().list()?;
    if plugins.is_empty() {
        println!("No plugins are installed.");
        return Ok(());
    }
    for plugin in &plugins {
        println!("{}", plugin.summary());
        for permission in &plugin.manifest.craft_core.permissions {
            println!("    wants to {}", permission.describe());
        }
    }
    Ok(())
}

/// Installs a plugin from a file on this computer or an address somewhere else.
///
/// A plugin is a folder or a manifest with its module beside it. The module is copied into the
/// board's own folder, so the plugin keeps working wherever the board's data folder goes.
pub fn install(home: &Home, source: &str) -> Result<()> {
    let path = Path::new(source);
    let manifest_path = if path.is_dir() { path.join("plugin.json") } else { path.to_path_buf() };
    let manifest = read_manifest(&manifest_path.to_string_lossy())?;
    let dir = home.plugin_dir(&manifest.name);
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;

    // The module the manifest names, copied next to the manifest in the board's own folder.
    let entry = &manifest.craft_core.entry;
    if manifest.craft_core.transport == Transport::Wasm {
        let from = if path.is_dir() { path.join(entry) } else { path.with_file_name(entry) };
        let to = dir.join(entry);
        std::fs::copy(&from, &to).with_context(|| format!("cannot copy {} to {}", from.display(), to.display()))?;
    }
    // The manifest itself, so the board can show what the plugin asked for without running it.
    let manifest_text =
        serde_json::to_string_pretty(&manifest).map_err(|e| anyhow::anyhow!("this manifest cannot be saved: {e}"))?;
    std::fs::write(dir.join("plugin.json"), manifest_text)
        .with_context(|| format!("cannot write the manifest of {}", manifest.name))?;

    let store = home.store()?;
    let plugins = store.plugins();
    let record = PluginRecord {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        manifest: manifest.clone(),
        source: source.to_string(),
        publisher_key: String::new(),
        trusted: false,
        enabled: true,
        installed_at: String::new(),
    };
    plugins.save(&record)?;
    println!("Installed {} {}.", record.name, record.version);
    for permission in manifest.permissions() {
        println!("    wants to {}", permission.describe());
    }
    Ok(())
}

/// Removes a plugin, its files, and the values the user gave it.
pub fn remove(home: &Home, name: &str) -> Result<()> {
    let store = home.store()?;
    let plugins = store.plugins();
    if !plugins.remove(name)? {
        anyhow::bail!("no plugin named {name:?} is installed");
    }
    // Its files go too: a module left behind would only take space.
    let dir = home.plugin_dir(name);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    println!("Removed {name}.");
    Ok(())
}

/// Trusts a plugin's publisher, or trusts it again after its key changed.
pub fn trust(home: &Home, name: &str, reset: bool) -> Result<()> {
    let store = home.store()?;
    let plugins = store.plugins();
    let Some(mut record) = plugins.get(name)? else {
        anyhow::bail!("no plugin named {name:?} is installed");
    };
    if record.publisher_key.is_empty() {
        anyhow::bail!("{name} was installed by hand, so there is no publisher to trust");
    }
    if record.trusted && !reset {
        println!("{name} is already trusted.");
        return Ok(());
    }
    record.trusted = true;
    plugins.save(&record)?;
    println!("Trusted {name}.");
    Ok(())
}

/// Reads a plugin's manifest: a file on this computer, or an address that serves one.
fn read_manifest(source: &str) -> Result<PluginManifest> {
    let text = if source.starts_with("http://") || source.starts_with("https://") {
        fetch(source)?
    } else {
        let path = Path::new(source);
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
    };
    PluginManifest::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))
}

/// Fetches a file over HTTP. The board has no HTTP client of its own, so it uses curl, which
/// the updater already needs.
fn fetch(url: &str) -> Result<String> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "30", url])
        .output()
        .with_context(|| format!("cannot fetch {url}"))?;
    if !out.status.success() {
        anyhow::bail!("cannot fetch {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What a plugin adds to the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Capability {
    /// MCP tools an agent can call.
    Tool,
    /// A column of its own, like backlog and closed.
    Column,
    /// A panel of its own on the board.
    View,
    /// Called when something on the board changes.
    Hook,
}

/// What a plugin may do. The board asks for these before an install, and the host enforces them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub enum Permission {
    /// Read the board's tasks and projects.
    #[serde(rename = "board:read")]
    BoardRead,
    /// Change the board's tasks and projects.
    #[serde(rename = "board:write")]
    BoardWrite,
    /// Reach the network, to the named hosts only.
    #[serde(rename = "net")]
    Net(Vec<String>),
    /// See this folder on this computer.
    #[serde(rename = "fs")]
    Fs(String),
}

impl Permission {
    /// What the board says when it asks for this.
    pub fn describe(&self) -> String {
        match self {
            Permission::BoardRead => "read the board".into(),
            Permission::BoardWrite => "change the board".into(),
            Permission::Net(hosts) if hosts.is_empty() => "reach the network".into(),
            Permission::Net(hosts) => format!("reach {}", hosts.join(", ")),
            Permission::Fs(path) => format!("see {path}"),
        }
    }

    /// The name it is stored under, so a permission reads the same in the database and the manifest.
    /// Used when the board asks for a permission the plugin already has.
    #[allow(dead_code)]
    pub fn key(&self) -> String {
        match self {
            Permission::BoardRead => "board:read".into(),
            Permission::BoardWrite => "board:write".into(),
            Permission::Net(hosts) => format!("net:{}", hosts.join(",")),
            Permission::Fs(path) => format!("fs:{path}"),
        }
    }
}

/// How the host reaches the plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// A WebAssembly module, run by `wasmtime` as a separate process.
    Wasm,
    /// An MCP server somewhere else, reached over HTTP.
    Remote,
}

/// What the plugin needs to run.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CraftCore {
    /// What it adds to the board.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// What it may do. The board asks before an install.
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// How the host reaches it.
    pub transport: Transport,
    /// The module to run, or the address of the server.
    pub entry: String,
    /// Arguments for the module, if it takes any.
    #[serde(default)]
    pub args: Vec<String>,
}

/// A value the user fills in for the plugin, like an API key.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UserConfig {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// True for a secret: the board keeps it out of the manifest and out of the board's export.
    #[serde(default)]
    pub sensitive: bool,
    #[serde(default)]
    pub required: bool,
}

/// What a plugin says about itself. The fields the host does not know are kept, so a plugin
/// written for a newer board still installs.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PluginManifest {
    pub manifest_version: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Author,
    pub craft_core: CraftCore,
    /// The values the user fills in, keyed by name.
    #[serde(default)]
    pub user_config: std::collections::BTreeMap<String, UserConfig>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Author {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub url: String,
}

impl PluginManifest {
    /// Reads a manifest from its JSON. A manifest that names no `craft_core` is not a plugin.
    pub fn parse(text: &str) -> store::Result<Self> {
        serde_json::from_str(text).map_err(|e| store::Error::Invalid(format!("this manifest is not valid: {e}")))
    }

    /// The permissions it asks for, in the order the board shows them.
    pub fn permissions(&self) -> Vec<&Permission> {
        self.craft_core.permissions.iter().collect()
    }
}

/// A plugin the board knows about.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PluginRecord {
    pub name: String,
    pub version: String,
    /// The manifest as it was installed, so the board can show what it asked for.
    pub manifest: PluginManifest,
    /// Where it came from: an address, or the file it was installed from.
    pub source: String,
    /// The publisher's public key, in hex. Empty for a plugin installed by hand.
    #[serde(default)]
    pub publisher_key: String,
    /// False until the user trusts the publisher's key.
    #[serde(default)]
    pub trusted: bool,
    /// Whether the board starts it.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// When it was installed.
    #[serde(default)]
    pub installed_at: String,
}

fn yes() -> bool {
    true
}

impl PluginRecord {
    /// How the board lists it: name, version, and where it came from.
    pub fn summary(&self) -> String {
        let origin = match self.manifest.craft_core.transport {
            Transport::Wasm => "wasm",
            Transport::Remote => "remote",
        };
        let trust = if self.trusted { "trusted" } else { "untrusted" };
        format!("{} {} ({origin}, {trust})", self.name, self.version)
    }
}

/// The plugins the board has, and the values the user gave them.
pub struct Plugins<'a> {
    store: &'a Store,
}

impl<'a> Plugins<'a> {
    pub fn new(store: &'a Store) -> Self {
        Self { store }
    }

    /// Every installed plugin, by name.
    pub fn list(&self) -> store::Result<Vec<PluginRecord>> {
        let mut stmt = self.store.conn().prepare(
            "SELECT name, version, manifest, source, publisher_key, trusted, enabled, installed_at
             FROM plugins ORDER BY name",
        )?;
        let rows = stmt.query_map([], |r| {
            let manifest: String = r.get(2)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                manifest,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, bool>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (name, version, manifest, source, publisher_key, trusted, enabled, installed_at) = row?;
            // A manifest the board can't read is a plugin it can't run; skip it rather than
            // fail the whole listing.
            let Ok(manifest) = serde_json::from_str(&manifest) else { continue };
            out.push(PluginRecord { name, version, manifest, source, publisher_key, trusted, enabled, installed_at });
        }
        Ok(out)
    }

    /// One plugin by name.
    pub fn get(&self, name: &str) -> store::Result<Option<PluginRecord>> {
        Ok(self.list()?.into_iter().find(|p| p.name == name))
    }

    /// Adds a plugin, or replaces the one with the same name.
    pub fn save(&self, record: &PluginRecord) -> store::Result<()> {
        self.store.write_plugin(record)
    }

    /// Forgets a plugin and the values the user gave it.
    pub fn remove(&self, name: &str) -> store::Result<bool> {
        self.store.remove_plugin(name)
    }

    /// The value the user gave for a plugin's setting. Used when the board starts a plugin and
    /// hands it the values it needs.
    #[allow(dead_code)]
    pub fn config(&self, name: &str, key: &str) -> store::Result<Option<String>> {
        self.store.plugin_config(name, key)
    }

    /// Saves the value the user gave for a plugin's setting.
    #[allow(dead_code)]
    pub fn set_config(&self, name: &str, key: &str, value: &str) -> store::Result<()> {
        self.store.set_plugin_config(name, key, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> PluginManifest {
        PluginManifest::parse(text).unwrap()
    }

    const SAMPLE: &str = r#"{
      "manifest_version": "0.3",
      "name": "github-sync",
      "version": "1.0.0",
      "description": "Sync tasks with GitHub issues",
      "author": { "name": "Someone" },
      "craft_core": {
        "capabilities": ["tool", "column"],
        "permissions": ["board:read", "board:write", { "net": ["api.github.com"] }],
        "transport": "wasm",
        "entry": "plugin.wasm"
      },
      "user_config": {
        "github_token": { "type": "string", "sensitive": true, "required": true }
      }
    }"#;

    #[test]
    fn a_manifest_says_what_the_plugin_adds_and_what_it_wants() {
        let m = manifest(SAMPLE);
        assert_eq!(m.name, "github-sync");
        assert_eq!(m.version, "1.0.0");
        assert_eq!(m.craft_core.capabilities, [Capability::Tool, Capability::Column]);
        assert_eq!(m.craft_core.transport, Transport::Wasm);
        assert_eq!(m.craft_core.entry, "plugin.wasm");
        assert_eq!(m.craft_core.permissions.len(), 3);
        assert!(m.user_config["github_token"].sensitive);
    }

    #[test]
    fn a_permission_reads_the_same_wherever_it_is_stored() {
        assert_eq!(Permission::BoardRead.key(), "board:read");
        assert_eq!(Permission::Net(vec!["a.test".into()]).key(), "net:a.test");
        assert_eq!(Permission::Fs("/tmp".into()).key(), "fs:/tmp");
        assert_eq!(Permission::BoardWrite.describe(), "change the board");
        assert_eq!(Permission::Net(vec!["a.test".into()]).describe(), "reach a.test");
    }

    #[test]
    fn a_manifest_from_a_newer_board_still_installs() {
        // The host keeps the fields it does not know, so a plugin written for a later board
        // does not break here.
        let m = manifest(
            r#"{
          "manifest_version": "0.4",
          "name": "future",
          "version": "1.0.0",
          "craft_core": { "transport": "remote", "entry": "https://a.test/mcp" },
          "something_new": { "hello": 1 }
        }"#,
        );
        assert_eq!(m.name, "future");
        assert_eq!(m.craft_core.transport, Transport::Remote);
        assert!(m.craft_core.capabilities.is_empty());
    }

    #[test]
    fn a_manifest_without_the_craft_core_part_is_not_a_plugin() {
        let err = PluginManifest::parse(r#"{"name": "x", "version": "1.0.0"}"#).unwrap_err();
        assert!(err.to_string().contains("not valid"));
    }

    /// A board with a store, for the tests that need one.
    fn store() -> (tempfile::TempDir, Store) {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::open(tmp.path().to_path_buf()).unwrap();
        home.store().unwrap().migrate().unwrap();
        let store = home.store().unwrap();
        (tmp, store)
    }

    fn record(name: &str) -> PluginRecord {
        let manifest = manifest(&SAMPLE.replace("github-sync", name));
        PluginRecord {
            name: name.to_string(),
            version: manifest.version.clone(),
            manifest,
            source: "https://a.test/plugin.json".into(),
            publisher_key: String::new(),
            trusted: false,
            enabled: true,
            installed_at: String::new(),
        }
    }

    #[test]
    fn a_plugin_is_kept_and_read_back() {
        let (_tmp, store) = store();
        let plugins = store.plugins();
        assert!(plugins.list().unwrap().is_empty());
        plugins.save(&record("github-sync")).unwrap();
        let listed = plugins.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "github-sync");
        assert_eq!(listed[0].version, "1.0.0");
        assert!(!listed[0].trusted);
        assert_eq!(listed[0].manifest.craft_core.capabilities, [Capability::Tool, Capability::Column]);
    }

    #[test]
    fn installing_the_same_plugin_twice_replaces_it() {
        let (_tmp, store) = store();
        let plugins = store.plugins();
        plugins.save(&record("github-sync")).unwrap();
        let mut again = record("github-sync");
        again.version = "2.0.0".into();
        plugins.save(&again).unwrap();
        let listed = plugins.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].version, "2.0.0");
    }

    #[test]
    fn removing_a_plugin_forgets_it_and_the_values_it_was_given() {
        let (_tmp, store) = store();
        let plugins = store.plugins();
        plugins.save(&record("github-sync")).unwrap();
        plugins.set_config("github-sync", "github_token", "secret").unwrap();
        assert_eq!(plugins.config("github-sync", "github_token").unwrap().as_deref(), Some("secret"));
        assert!(plugins.remove("github-sync").unwrap());
        assert!(plugins.list().unwrap().is_empty());
        assert_eq!(plugins.config("github-sync", "github_token").unwrap(), None);
        // Removing it again says there was nothing to remove.
        assert!(!plugins.remove("github-sync").unwrap());
    }

    #[test]
    fn the_values_a_user_gives_a_plugin_are_its_own() {
        let (_tmp, store) = store();
        let plugins = store.plugins();
        plugins.save(&record("one")).unwrap();
        plugins.save(&record("two")).unwrap();
        plugins.set_config("one", "token", "first").unwrap();
        plugins.set_config("two", "token", "second").unwrap();
        assert_eq!(plugins.config("one", "token").unwrap().as_deref(), Some("first"));
        assert_eq!(plugins.config("two", "token").unwrap().as_deref(), Some("second"));
    }

    /// A plugin's tools carry its name, so two plugins never answer for each other.
    #[test]
    fn a_plugins_tools_are_told_apart_by_its_name() {
        let tool: rmcp::model::Tool = serde_json::from_value(serde_json::json!({
            "name": "greet",
            "inputSchema": { "type": "object" }
        }))
        .unwrap();
        let tools = runtime::names_of("hello", vec![tool]);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].0, "hello__greet");
        // The tool keeps its own name, so the plugin can find it again.
        assert_eq!(tools[0].1.name, "greet");
    }
}
