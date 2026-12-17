//! The Craft Zero desktop shell.
//!
//! The app does not implement the API itself: it starts the Rust core as a
//! sidecar on loopback and points the webview at it. The same frontend then
//! runs unchanged in the browser against a deployed server.

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Manager, RunEvent, State};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

/// What the webview needs to know about the running sidecar.
#[derive(Default)]
struct SidecarState {
    port: Mutex<Option<u16>>,
    token: Mutex<Option<String>>,
    child: Mutex<Option<CommandChild>>,
}

/// The base URL the webview should use for API calls.
///
/// The port is only known once the sidecar has printed it, so this returns an
/// empty string until then. The webview polls until the value is a real URL;
/// returning a placeholder port would send the first requests to whatever
/// happens to listen there.
#[tauri::command]
fn api_base(state: State<'_, SidecarState>) -> String {
    let port = state.port.lock().ok().and_then(|port| *port);
    match port {
        Some(port) => format!("http://127.0.0.1:{port}/api"),
        None => String::new(),
    }
}

/// The bearer token the sidecar expects.
#[tauri::command]
fn api_token(state: State<'_, SidecarState>) -> Option<String> {
    state.token.lock().ok().and_then(|token| token.clone())
}

/// Generate a random token for the sidecar.
fn generate_token() -> String {
    use rand::Rng;
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

    let mut rng = rand::thread_rng();
    (0..48)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

/// Install the server configuration into the app's config directory.
///
/// Loco looks for `config/` relative to the working directory, and the
/// desktop app has none, so the configuration is copied out of the bundle
/// and the sidecar is pointed at it.
fn install_config(app: &tauri::AppHandle) -> std::io::Result<String> {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    let config = dir.join("config");
    std::fs::create_dir_all(&config)?;

    // A development build has no resource directory, so the configuration is
    // taken from the repository instead.
    let source = app
        .path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join("config"))
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(|| {
            // crates/server/config, relative to apps/desktop/src-tauri.
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("..")
                .join("crates")
                .join("server")
                .join("config")
        });

    if source != config {
        if source.is_dir() {
            for entry in std::fs::read_dir(&source)? {
                let entry = entry?;
                let name = entry.file_name();
                if name.to_string_lossy().ends_with(".yaml") {
                    std::fs::copy(entry.path(), config.join(&name))?;
                }
            }
        }
    }

    Ok(config.display().to_string())
}

/// The path of the SQLite file the sidecar uses.
fn database_path(app: &tauri::AppHandle) -> String {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    std::fs::create_dir_all(&dir).ok();
    let path = dir.join("craft-zero.sqlite");
    // A SQLite URL needs forward slashes, even on Windows.
    let path = path.display().to_string().replace('\\', "/");
    format!("sqlite://{path}?mode=rwc")
}

/// Read the port the sidecar printed on startup.
fn parse_port(line: &str) -> Option<u16> {
    let trimmed = line.trim();
    let value = trimmed
        .strip_prefix("LISTENING ")
        .unwrap_or(trimmed)
        .trim();
    value.parse().ok()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        // The web bundle reaches the sidecar over HTTP and keeps its session
        // token in the plugin store, so both plugins are registered here.
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(SidecarState::default())
        .invoke_handler(tauri::generate_handler![api_base, api_token])
        .setup(|app| {
            let token = generate_token();
            let database = database_path(app.handle());
            let config = match install_config(app.handle()) {
                Ok(config) => config,
                Err(err) => {
                    eprintln!("[craft-zero] could not install the configuration: {err}");
                    String::new()
                }
            };

            // The sidecar reads its configuration from this folder.
            let mut command = app.shell().sidecar("craft-zero-sidecar").map_err(|err| {
                eprintln!("[craft-zero] could not resolve the sidecar: {err}");
                err
            })?;

            command = command.env("LOCO_CONFIG_FOLDER", &config);

            eprintln!("[craft-zero] starting the sidecar with config {config}");
            let sidecar = command.args([
                "--port",
                "0",
                "--token",
                &token,
                "--db",
                &database,
            ]);

            let (mut rx, child) = sidecar.spawn().map_err(|err| {
                eprintln!("[craft-zero] could not spawn the sidecar: {err}");
                err
            })?;
            eprintln!("[craft-zero] the sidecar is running");

            let state = app.state::<SidecarState>();
            *state.child.lock().expect("sidecar child lock") = Some(child);
            *state.token.lock().expect("sidecar token lock") = Some(token.clone());

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = rx.recv().await {
                    match event {
                        CommandEvent::Stdout(line) => {
                            let text = String::from_utf8_lossy(&line);
                            eprintln!("[craft-zero:sidecar] {}", text.trim());

                            if let Some(port) = parse_port(&text) {
                                let state = handle.state::<SidecarState>();
                                let mut slot = state.port.lock().expect("port lock");
                                *slot = Some(port);
                            }
                        }
                        CommandEvent::Stderr(line) => {
                            let text = String::from_utf8_lossy(&line);
                            eprintln!("[craft-zero:sidecar] {}", text.trim());
                        }
                        CommandEvent::Terminated(payload) => {
                            eprintln!("[craft-zero:sidecar] terminated: {payload:?}");
                            break;
                        }
                        _ => {}
                    }
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build the Craft Zero desktop app")
        .run(|_app, event| {
            if let RunEvent::ExitRequested { .. } = event {
                // The sidecar is a child process; stop it with the app.
                let state = _app.state::<SidecarState>();
                let child = state.child.lock().expect("child lock").take();
                if let Some(child) = child {
                    let _ = child.kill();
                }
            }
        });
}
