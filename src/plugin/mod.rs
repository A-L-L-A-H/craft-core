//! Plugins add capabilities to the board without touching the host: a plugin is an MCP server,
//! so its tools show up in `tools/list` like the built-in ones, and the board can change without
//! breaking it.
//!
//! A plugin's manifest says what it wants: which capabilities it adds, and which permissions it
//! needs. The permissions are the user's decision, so the board shows them before an install.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::home::Home;
use crate::store::{self, Store};

pub mod auth;
pub mod board;
pub mod events;
pub mod file;
pub mod net;
pub mod registry;
pub mod runtime;

/// What a plugin wants to do. Every host function checks this against the permissions the
/// manifest named, so there is one gate and not many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Read the board's tasks and projects.
    ReadBoard,
    /// Change the board's tasks and projects.
    WriteBoard,
    /// Say who someone is, when the board asks.
    AuthJudge,
    /// Reach a host on the network.
    Net(String),
    /// See a path on this computer.
    Fs(PathBuf),
}

/// True when the host the plugin named is the one it wants to reach.
///
/// A permission names a host exactly, or with a leading `*.` for any host under it. A host
/// that is not named is not reached.
fn host_matches(named: &str, host: &str) -> bool {
    let named = named.trim().to_ascii_lowercase();
    let host = host.trim().to_ascii_lowercase();
    if named == host {
        return true;
    }
    // A wildcard covers the hosts under it, and no further.
    if let Some(suffix) = named.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    false
}

/// True when the path is inside the folder the manifest named.
///
/// The folder is compared as a path, not as a string, so `..` cannot walk out of it. A path
/// that is the folder itself is inside it.
fn path_is_inside(folder: &str, wanted: &Path) -> bool {
    let folder = Path::new(folder);
    // Both are made absolute against the current folder, so a relative permission means the
    // same thing as it does when the plugin is started.
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let wanted = std::fs::canonicalize(wanted).unwrap_or_else(|_| wanted.to_path_buf());
    wanted.starts_with(&folder)
}

/// Starts every plugin that is installed and turned on, and hands them to the board.
///
/// A plugin that cannot start is reported and skipped: the board still works without it.
pub async fn start_all(home: &Home) -> Vec<std::sync::Arc<runtime::Running>> {
    let store = match home.store() {
        Ok(store) => store,
        Err(e) => {
            eprintln!("craft-zero: cannot read the plugins: {e}");
            return Vec::new();
        }
    };
    let plugins = match store.plugins().list() {
        Ok(plugins) => plugins,
        Err(e) => {
            eprintln!("craft-zero: cannot read the plugins: {e}");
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
            Err(e) => eprintln!("craft-zero: {} did not start: {e}", record.name),
        }
    }
    running
}

/// Starts one plugin and asks it what it can do.
async fn start_one(home: &Home, record: &PluginRecord) -> Result<std::sync::Arc<runtime::Running>> {
    let entry = match record.manifest.craft_zero.transport {
        Transport::Wasm => home.plugin_dir(&record.name).join(&record.manifest.craft_zero.entry),
        Transport::Remote => {
            anyhow::bail!("a plugin from an address needs the network, which this board does not use yet");
        }
    };
    // The board the plugin may reach. It is the board itself, not a copy of it, so a plugin
    // that may write writes the board the person is looking at.
    let board = board::Board::new(home.clone());
    let running = runtime::start(record, &entry, Some(board)).await?;
    Ok(std::sync::Arc::new(running))
}

/// How large a plugin's module may be, and how many plugins the board takes. A board is for one
/// person, so a handful of plugins is plenty; the limits keep a wrong download from filling the
/// disk.
const MAX_MODULE_BYTES: usize = 32 * 1024 * 1024;
const MAX_PLUGINS: usize = 64;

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
        for permission in &plugin.manifest.craft_zero.permissions {
            println!("    wants to {}", permission.describe());
        }
    }
    Ok(())
}

/// Installs a plugin from a file on this computer, or from the marketplace by name.
///
/// A plugin is a folder or a manifest with its module beside it. The module is copied into the
/// board's own folder, so the plugin keeps working wherever the board's data folder goes.
pub fn install(home: &Home, source: &str, registry: Option<&str>) -> Result<()> {
    // A path on this computer, or a name in the marketplace.
    let looks_like_a_path =
        source.starts_with('/') || source.starts_with('.') || source.starts_with('~') || Path::new(source).exists();
    if !looks_like_a_path {
        let (registry, _) = registry_list(registry_url(registry))?;
        return install_from_registry(home, &registry, source);
    }

    let path = Path::new(source);
    let manifest_path = if path.is_dir() { path.join("plugin.json") } else { path.to_path_buf() };
    let manifest = read_manifest(&manifest_path.to_string_lossy())?;
    let dir = home.plugin_dir(&manifest.name);
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;

    // The module the manifest names, copied next to the manifest in the board's own folder.
    let entry = &manifest.craft_zero.entry;
    if manifest.craft_zero.transport == Transport::Wasm {
        let from = if path.is_dir() { path.join(entry) } else { path.with_file_name(entry) };
        let size = std::fs::metadata(&from).map(|m| m.len() as usize).unwrap_or(0);
        if size > MAX_MODULE_BYTES {
            anyhow::bail!("{} is too large to install", manifest.name);
        }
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
    let installed = plugins.list()?;
    if installed.len() >= MAX_PLUGINS && !installed.iter().any(|p| p.name == manifest.name) {
        anyhow::bail!("the board already has {MAX_PLUGINS} plugins; remove one first");
    }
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
    sync_columns(home, &manifest)?;
    println!("Installed {} {}.", record.name, record.version);
    for permission in manifest.permissions() {
        println!("    wants to {}", permission.describe());
    }
    Ok(())
}

/// The marketplace the board looks in when the user names none.
pub const REGISTRY: &str = "https://A-L-L-A-H.github.io/craft-zero/registry/index.json";

/// The marketplace to use: the one the user names, or the default.
fn registry_url(registry: Option<&str>) -> &str {
    registry.unwrap_or(REGISTRY)
}

/// Shows what the marketplace has.
pub fn search(registry: Option<&str>) -> Result<()> {
    let (_, plugins) = registry_list(registry_url(registry))?;
    if plugins.is_empty() {
        println!("The marketplace has no plugins yet.");
        return Ok(());
    }
    for plugin in plugins {
        println!("{} {} — {}", plugin.name, plugin.version, plugin.description);
    }
    Ok(())
}

/// Installs a plugin the registry lists.
///
/// The module is checked against the digest and the publisher's signature before it is kept, and
/// the publisher's key is pinned the first time it is seen. A publisher whose key changed is
/// refused until the user says otherwise, so a broken registry cannot swap a plugin for another.
pub fn install_from_registry(home: &Home, registry: &registry::Registry, name: &str) -> Result<()> {
    let entry = registry.find(name).ok_or_else(|| anyhow::anyhow!("the registry has no plugin named {name:?}"))?;
    // The publisher's key is pinned the first time the board sees it. A publisher whose key
    // changed is refused before anything is downloaded, so the board never runs what a changed
    // key would bring.
    let store = home.store()?;
    let plugins = store.plugins();
    let known = plugins.get(&entry.name)?;
    if let Some(known) = known.as_ref()
        && !known.publisher_key.is_empty()
        && known.publisher_key != entry.publisher_key
        && !known.trusted
    {
        anyhow::bail!(
            "{}'s publisher changed its key; run `craft-zero plugin trust {} --reset` to trust it again",
            entry.name,
            entry.name
        );
    }
    let first_time = known.is_none();
    let trusted = known.map(|k| k.trusted).unwrap_or(false);

    let bytes = fetch_bytes(&entry.url)?;
    if bytes.len() > MAX_MODULE_BYTES {
        anyhow::bail!("{} is too large to install", entry.name);
    }
    if registry::digest(&bytes) != entry.digest {
        anyhow::bail!("{} does not match the digest the registry gives", entry.name);
    }
    registry::verify(entry, &bytes)?;

    // The manifest is beside the module, or the registry points at one.
    let manifest_text = fetch_bytes(&manifest_url(entry))?;
    let manifest =
        PluginManifest::parse(&String::from_utf8_lossy(&manifest_text)).map_err(|e| anyhow::anyhow!("{e}"))?;

    let dir = home.plugin_dir(&manifest.name);
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let module = dir.join(&manifest.craft_zero.entry);
    std::fs::write(&module, &bytes).with_context(|| format!("cannot write {}", module.display()))?;
    let manifest_json =
        serde_json::to_string_pretty(&manifest).map_err(|e| anyhow::anyhow!("this manifest cannot be saved: {e}"))?;
    std::fs::write(dir.join("plugin.json"), manifest_json)
        .with_context(|| format!("cannot write the manifest of {}", manifest.name))?;

    plugins.save(&PluginRecord {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        manifest: manifest.clone(),
        source: entry.url.clone(),
        publisher_key: entry.publisher_key.clone(),
        trusted,
        enabled: true,
        installed_at: String::new(),
    })?;
    sync_columns(home, &manifest)?;
    println!("Installed {} {}.", entry.name, entry.version);
    if first_time {
        println!(
            "    Its publisher's key is new, so the board pins it. Run `craft-zero plugin trust {}` to trust it.",
            entry.name
        );
    }
    Ok(())
}

/// Where the manifest of a registry entry is: beside the module.
fn manifest_url(entry: &registry::Entry) -> String {
    if !entry.manifest_url.is_empty() {
        return entry.manifest_url.clone();
    }
    // The manifest sits next to the module, with the same name and another ending.
    match entry.url.rsplit_once('/') {
        Some((before, module)) => {
            let stem = module.strip_suffix(".wasm").unwrap_or(module);
            format!("{before}/{stem}.json")
        }
        None => "plugin.json".to_string(),
    }
}

/// Turns on the columns a plugin brought, and turns off the ones it no longer has.
fn sync_columns(home: &Home, manifest: &PluginManifest) -> Result<()> {
    let store = home.store()?;
    let wanted: Vec<String> = manifest
        .craft_zero
        .capabilities
        .iter()
        .filter(|c| **c == Capability::Column)
        .map(|_| column_name(&manifest.name))
        .collect();
    for column in wanted {
        store.set_plugin_column(&column, true)?;
    }
    sync_fields(&store, manifest)?;
    Ok(())
}

/// Makes the fields a plugin brings.
///
/// A field is a column every task can have. It is made when the plugin is installed, and
/// it stays when the plugin is taken away: the tasks that hold it still do, and a plugin
/// that is installed again finds it already there.
fn sync_fields(store: &Store, manifest: &PluginManifest) -> Result<()> {
    if !manifest.craft_zero.capabilities.contains(&Capability::Field) {
        return Ok(());
    }
    for (name, kind) in &manifest.craft_zero.fields {
        // The plugin's name keeps two plugins' fields apart, as it does for columns.
        let column = crate::schema::Column::data(&field_name(&manifest.name, name), *kind);
        crate::schema::add_column(store, crate::schema::TASKS, &column)?;
    }
    Ok(())
}

/// The name of the field a plugin brings.
///
/// The plugin's name keeps two plugins' fields apart, so one plugin's field never takes
/// another's place. A dot would say so, but a column's name goes into SQL as it is, so
/// the two are joined by an underscore instead.
pub fn field_name(plugin: &str, field: &str) -> String {
    format!("{plugin}_{field}")
}

/// The column a plugin brings. The plugin's name keeps two plugins' columns apart.
fn column_name(plugin: &str) -> String {
    format!("{plugin}.column")
}

/// The titles of the columns the plugins brought, by the column's name. A plugin names its
/// column in its manifest, so the board shows "In review" rather than the column's own name.
pub fn column_titles(store: &Store) -> std::collections::BTreeMap<String, String> {
    let mut titles = std::collections::BTreeMap::new();
    let Ok(plugins) = store.plugins().list() else { return titles };
    for plugin in plugins {
        let column = column_name(&plugin.name);
        let Some(title) = plugin.manifest.craft_zero.column_title.as_ref() else { continue };
        titles.insert(column, title.clone());
    }
    titles
}

/// Removes a plugin, its files, and the values the user gave it.
pub fn remove(home: &Home, name: &str) -> Result<()> {
    let store = home.store()?;
    let plugins = store.plugins();
    let Some(record) = plugins.get(name)? else {
        anyhow::bail!("no plugin named {name:?} is installed");
    };
    // Its column goes with it, but only when no task sits in it.
    let column = column_name(name);
    store.set_plugin_column(&column, false)?;
    plugins.remove(name)?;
    // Its files go too: a module left behind would only take space.
    let dir = home.plugin_dir(name);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = record;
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
    Ok(String::from_utf8_lossy(&fetch_bytes(url)?).into_owned())
}

/// Fetches a file over HTTP, as bytes.
fn fetch_bytes(url: &str) -> Result<Vec<u8>> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "30", url])
        .output()
        .with_context(|| format!("cannot fetch {url}"))?;
    if !out.status.success() {
        anyhow::bail!("cannot fetch {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

/// The registry the board looks in, and the plugins it lists.
pub fn registry_list(url: &str) -> Result<(registry::Registry, Vec<registry::Entry>)> {
    let registry = registry::Registry::parse(&fetch(url)?)?;
    let plugins = registry.plugins.clone();
    Ok((registry, plugins))
}

/// What a plugin adds to the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Capability {
    /// MCP tools an agent can call.
    Tool,
    /// A column of its own, like backlog and closed.
    Column,
    /// A field of its own, that every task can hold.
    Field,
    /// A panel of its own on the board.
    View,
    /// Told when something on the board changes.
    Events,
    /// Told when something on the board changes. The name it had before the board spoke
    /// the Events extension; it still works, so a plugin written for it keeps hearing.
    #[serde(alias = "hook")]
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
    /// Say who someone is, when the board asks.
    #[serde(rename = "auth:judge")]
    AuthJudge,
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
            Permission::AuthJudge => "say who someone is".into(),
            Permission::Net(hosts) if hosts.is_empty() => "reach the network".into(),
            Permission::Net(hosts) => format!("reach {}", hosts.join(", ")),
            Permission::Fs(path) => format!("see {path}"),
        }
    }

    /// True when this permission lets the plugin do what the action says.
    ///
    /// This is the one place a permission is checked. Every path from a plugin to the board,
    /// the network or the disk goes through it, so a permission the manifest does not name
    /// stops the plugin there.
    pub fn allows(&self, action: &Action) -> bool {
        match (self, action) {
            (Permission::BoardRead, Action::ReadBoard) => true,
            (Permission::BoardWrite, Action::WriteBoard) => true,
            (Permission::AuthJudge, Action::AuthJudge) => true,
            (Permission::Net(hosts), Action::Net(host)) => hosts.iter().any(|h| host_matches(h, host)),
            // A folder the manifest named is the only folder the plugin sees. A path inside it
            // is allowed; anything else is not.
            (Permission::Fs(path), Action::Fs(wanted)) => path_is_inside(path, wanted),
            _ => false,
        }
    }

    /// The folders this permission opens, as the host paths they are.
    pub fn folders(&self) -> Vec<PathBuf> {
        match self {
            Permission::Fs(path) => vec![PathBuf::from(path)],
            _ => Vec::new(),
        }
    }

    /// The name it is stored under, so a permission reads the same in the database and the manifest.
    #[allow(dead_code)]
    pub fn key(&self) -> String {
        match self {
            Permission::BoardRead => "board:read".into(),
            Permission::BoardWrite => "board:write".into(),
            Permission::AuthJudge => "auth:judge".into(),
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
pub struct CraftZero {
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
    /// The title of the column this plugin adds, when it adds one. The board shows this
    /// instead of the column's own name.
    #[serde(default)]
    pub column_title: Option<String>,
    /// Arguments for the module, if it takes any.
    #[serde(default)]
    pub args: Vec<String>,
    /// The fields this plugin brings, by name and what they hold.
    ///
    /// A field is a column every task can have. The board makes it when the plugin is
    /// installed, and keeps it when the plugin is taken away: the tasks that hold it still
    /// do.
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, crate::schema::ColumnKind>,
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
    /// What the plugin needs to run. The key was `craft_core` before the rename, and a plugin
    /// published then still names it that way, so both are read.
    #[serde(alias = "craft_core")]
    pub craft_zero: CraftZero,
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
    /// Reads a manifest from its JSON. A manifest that names no `craft_zero` is not a plugin.
    pub fn parse(text: &str) -> store::Result<Self> {
        serde_json::from_str(text).map_err(|e| store::Error::Invalid(format!("this manifest is not valid: {e}")))
    }

    /// The permissions it asks for, in the order the board shows them.
    pub fn permissions(&self) -> Vec<&Permission> {
        self.craft_zero.permissions.iter().collect()
    }

    /// True when the plugin may do what the action says.
    ///
    /// This is the gate every host function goes through: the plugin's manifest says what it
    /// wants, and the host checks it here before doing anything. A plugin that asked for
    /// nothing gets nothing.
    pub fn allows(&self, action: &Action) -> bool {
        self.craft_zero.permissions.iter().any(|p| p.allows(action))
    }

    /// The folders the plugin may see on this computer.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.craft_zero.permissions.iter().flat_map(|p| p.folders()).collect()
    }

    /// True when the plugin may reach a host on the network.
    pub fn reaches(&self, host: &str) -> bool {
        self.allows(&Action::Net(host.to_string()))
    }

    /// True when the plugin may see a path on this computer.
    pub fn sees(&self, path: &Path) -> bool {
        self.allows(&Action::Fs(path.to_path_buf()))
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
        let origin = match self.manifest.craft_zero.transport {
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
      "craft_zero": {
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
        assert_eq!(m.craft_zero.capabilities, [Capability::Tool, Capability::Column]);
        assert_eq!(m.craft_zero.transport, Transport::Wasm);
        assert_eq!(m.craft_zero.entry, "plugin.wasm");
        assert_eq!(m.craft_zero.permissions.len(), 3);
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
          "craft_zero": { "transport": "remote", "entry": "https://a.test/mcp" },
          "something_new": { "hello": 1 }
        }"#,
        );
        assert_eq!(m.name, "future");
        assert_eq!(m.craft_zero.transport, Transport::Remote);
        assert!(m.craft_zero.capabilities.is_empty());
    }

    #[test]
    fn a_manifest_without_the_craft_zero_part_is_not_a_plugin() {
        let err = PluginManifest::parse(r#"{"name": "x", "version": "1.0.0"}"#).unwrap_err();
        assert!(err.to_string().contains("not valid"));
    }

    /// A plugin published before the rename names its part `craft_core`, and it still installs.
    #[test]
    fn a_manifest_from_before_the_rename_still_installs() {
        let m = manifest(
            r#"{
              "manifest_version": "0.3",
              "name": "old",
              "version": "1.0.0",
              "craft_core": { "transport": "wasm", "entry": "old.wasm", "capabilities": ["tool"] }
            }"#,
        );
        assert_eq!(m.craft_zero.entry, "old.wasm");
        assert_eq!(m.craft_zero.capabilities, [Capability::Tool]);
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
        assert_eq!(listed[0].manifest.craft_zero.capabilities, [Capability::Tool, Capability::Column]);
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

    /// A plugin that brings a column adds it to the board, and takes it away again.
    #[test]
    fn a_plugin_that_brings_a_column_adds_it_and_takes_it_away() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::open(tmp.path().join("home").to_path_buf()).unwrap();
        home.store().unwrap().migrate().unwrap();

        let manifest = manifest(
            r#"{
              "manifest_version": "0.3",
              "name": "review2",
              "version": "1.0.0",
              "craft_zero": {
                "capabilities": ["column"],
                "permissions": ["board:write"],
                "transport": "wasm",
                "entry": "p.wasm",
                "column_title": "In review"
              }
            }"#,
        );
        let store = home.store().unwrap();
        store
            .plugins()
            .save(&PluginRecord {
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                manifest: manifest.clone(),
                source: "https://a.test/plugin.json".into(),
                publisher_key: String::new(),
                trusted: false,
                enabled: true,
                installed_at: String::new(),
            })
            .unwrap();
        sync_columns(&home, &manifest).unwrap();

        let statuses = store.all_statuses().unwrap();
        assert!(statuses.contains(&"review2.column".to_string()), "{statuses:?}");
        // The board shows the title the plugin gave the column.
        let titles = column_titles(&store);
        assert_eq!(titles.get("review2.column").map(String::as_str), Some("In review"));

        // Taking the plugin away takes the column with it.
        let column = "review2.column";
        store.set_plugin_column(column, false).unwrap();
        assert!(!store.all_statuses().unwrap().contains(&column.to_string()));
    }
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

    /// A plugin from a marketplace is checked before it is kept, and a publisher whose key
    /// changed is refused.
    #[test]
    fn a_plugin_from_a_marketplace_is_checked_before_it_is_kept() {
        use base64::Engine;
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        use p256::ecdsa::{Signature, SigningKey};

        let tmp = tempfile::tempdir().unwrap();
        let home = Home::open(tmp.path().join("home").to_path_buf()).unwrap();
        home.store().unwrap().migrate().unwrap();

        // A publisher's key, and the signature it makes over the module's digest.
        let key = SigningKey::from_bytes(&[5u8; 32].into()).unwrap();
        let module = b"a module";
        use sha2::Digest;
        let digest = sha2::Sha256::digest(module);
        let signature: Signature = key.sign_prehash(&digest).unwrap();
        let public = key.verifying_key().to_sec1_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();

        let folder = tmp.path().join("published");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("hello.wasm"), module).unwrap();
        std::fs::write(
            folder.join("hello.json"),
            r#"{
              "manifest_version": "0.3",
              "name": "hello",
              "version": "1.0.0",
              "description": "A plugin that says hello.",
              "craft_zero": {
                "capabilities": ["tool"],
                "permissions": [],
                "transport": "wasm",
                "entry": "hello.wasm"
              }
            }"#,
        )
        .unwrap();

        let entry = registry::Entry {
            name: "hello".into(),
            version: "1.0.0".into(),
            description: "A plugin that says hello.".into(),
            url: format!("file://{}/hello.wasm", folder.display()),
            manifest_url: String::new(),
            digest: registry::digest(module),
            publisher_key: public.clone(),
            signature: base64::engine::general_purpose::STANDARD.encode(signature.to_bytes()),
        };
        let registry = registry::Registry { plugins: vec![entry.clone()] };

        install_from_registry(&home, &registry, "hello").unwrap();
        let plugins = home.store().unwrap().plugins().list().unwrap();
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].name, "hello");
        assert_eq!(plugins[0].publisher_key, public);
        // The publisher is new, so the board waits for the user to trust it.
        assert!(!plugins[0].trusted);
        assert!(home.plugin_dir("hello").join("hello.wasm").exists());

        // A publisher whose key changed is refused, until the user says otherwise.
        let other = SigningKey::from_bytes(&[6u8; 32].into()).unwrap();
        let mut changed = entry.clone();
        changed.publisher_key = other.verifying_key().to_sec1_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let changed = registry::Registry { plugins: vec![changed] };
        let err = install_from_registry(&home, &changed, "hello").unwrap_err().to_string();
        assert!(err.contains("changed its key"), "{err}");
    }
}

#[cfg(test)]
mod field_tests {
    use super::*;
    use crate::home::Home;
    use crate::store::TaskPatch;

    /// A board with a store, for the tests that need one.
    fn board() -> (tempfile::TempDir, Home) {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::open(tmp.path().join("home").to_path_buf()).unwrap();
        home.store().unwrap().migrate().unwrap();
        (tmp, home)
    }

    /// A manifest that brings a field.
    fn manifest_with_field() -> PluginManifest {
        PluginManifest::parse(
            r#"{
              "manifest_version": "0.3",
              "name": "crm",
              "version": "1.0.0",
              "craft_zero": {
                "capabilities": ["field"],
                "permissions": ["board:read", "board:write"],
                "transport": "wasm",
                "entry": "crm.wasm",
                "fields": { "customer_id": "text" }
              }
            }"#,
        )
        .unwrap()
    }

    /// A plugin that brings a field makes the column, and the column is in the shape.
    #[test]
    fn a_plugin_that_brings_a_field_makes_the_column() {
        let (_dir, home) = board();
        let manifest = manifest_with_field();
        sync_columns(&home, &manifest).unwrap();

        let store = home.store().unwrap();
        let columns = crate::schema::columns(&store, crate::schema::TASKS).unwrap();
        assert!(columns.iter().any(|c| c.name == "crm_customer_id" && !c.core), "{columns:?}");
    }

    /// The column is really in the database, so a task can hold it.
    #[test]
    fn the_column_is_in_the_database() {
        let (_dir, home) = board();
        sync_columns(&home, &manifest_with_field()).unwrap();

        let store = home.store().unwrap();
        let names: Vec<String> = store
            .conn()
            .prepare("PRAGMA table_info(tasks)")
            .unwrap()
            .query_map([], |r| r.get(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(names.contains(&"crm_customer_id".to_string()), "{names:?}");
    }

    /// A value written to the column is read back.
    #[test]
    fn a_value_in_the_field_is_read_back() {
        let (_dir, home) = board();
        sync_columns(&home, &manifest_with_field()).unwrap();

        let store = home.store().unwrap();
        let project = store.create_project("api", "", None).unwrap();
        let task = store.create_task(project.id, "A customer", "").unwrap();
        store
            .update_task(
                task.id,
                TaskPatch {
                    fields: [("crm_customer_id".to_string(), serde_json::Value::from("acme"))].into_iter().collect(),
                    ..Default::default()
                },
            )
            .unwrap();

        let read = store.get_task(task.id).unwrap();
        assert_eq!(read.extras.get("crm_customer_id"), Some(&serde_json::Value::from("acme")));
    }

    /// A field the board does not have is refused rather than written.
    #[test]
    fn a_field_the_board_does_not_have_is_refused() {
        let (_dir, home) = board();
        let store = home.store().unwrap();
        let project = store.create_project("api", "", None).unwrap();
        let task = store.create_task(project.id, "A task", "").unwrap();
        let err = store
            .update_task(
                task.id,
                TaskPatch {
                    fields: [("nope".to_string(), serde_json::Value::from("x"))].into_iter().collect(),
                    ..Default::default()
                },
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("no field named"), "{err}");
    }

    /// Two plugins' fields do not take each other's place.
    #[test]
    fn two_plugins_fields_do_not_take_each_others_place() {
        assert_eq!(field_name("crm", "customer_id"), "crm_customer_id");
        assert_eq!(field_name("billing", "customer_id"), "billing_customer_id");
        assert_ne!(field_name("crm", "id"), field_name("billing", "id"));
    }

    /// A plugin that brings no field changes nothing.
    #[test]
    fn a_plugin_that_brings_no_field_changes_nothing() {
        let (_dir, home) = board();
        let manifest = PluginManifest::parse(
            r#"{"manifest_version":"0.3","name":"p","version":"1.0.0",
               "craft_zero":{"capabilities":["tool"],"transport":"wasm","entry":"p.wasm"}}"#,
        )
        .unwrap();
        sync_columns(&home, &manifest).unwrap();
        let store = home.store().unwrap();
        let data = crate::schema::data_columns(&store, crate::schema::TASKS).unwrap();
        assert!(data.is_empty(), "{data:?}");
    }
}
