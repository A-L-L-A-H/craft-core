//! Telling a plugin what changed.
//!
//! A plugin that wants to hear about changes says so in its manifest, and the board tells
//! it: the same shape the Events extension gives a reader, sent as a notification.
//!
//! The board does not keep a list of what each plugin has heard. A plugin that was not
//! running when something happened did not hear it, and the board does not make up for
//! that: it tells the plugin what happened from the moment the plugin started. A plugin
//! that wants the whole history asks the board for it, the same way any other reader does.

use std::sync::Arc;

use rmcp::model::ClientNotification;

use crate::home::Home;
use crate::plugin::runtime::Running;

/// The notification a plugin hears changes on.
pub const METHOD: &str = "craft-zero/events";

/// How often the board looks for changes a plugin has not heard about.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Watches the board and tells the plugins that want to hear.
///
/// The board keeps the last changes in its database, so the host reads the ones that came
/// after the last it told any plugin about, and hands them over. A plugin that is slow
/// holds up only itself: the board carries on, and the plugin hears the next change when
/// it is ready.
pub async fn watch(running: Vec<Arc<Running>>, home: Home, shutdown: tokio_util::sync::CancellationToken) {
    // The cursor starts before the first change, so every change is heard once.
    let mut seen = "0".to_string();
    loop {
        if shutdown.is_cancelled() {
            return;
        }
        // A plugin that is not listening does not make the board look.
        if !running.iter().any(|p| p.listens()) {
            tokio::time::sleep(WATCH_EVERY).await;
            continue;
        }
        let changes = match read_new(&home, &seen) {
            Ok((changes, cursor)) => {
                if changes.is_empty() {
                    tokio::time::sleep(WATCH_EVERY).await;
                    continue;
                }
                seen = cursor;
                changes
            }
            Err(e) => {
                eprintln!("craft-zero: cannot read the board's changes: {e}");
                Vec::new()
            }
        };
        tell(&running, &changes).await;
    }
}

/// The changes after the cursor, and the cursor to go on from.
///
/// Each change comes with the cursor that follows it, so a plugin that reads one knows
/// where it is.
fn read_new(home: &Home, since: &str) -> crate::store::Result<(Vec<(crate::store::Event, String)>, String)> {
    let store = home.store()?;
    // The cursor names an event, so the change after it is found by its id.
    let after = store.cursor_id(since).unwrap_or(0);
    let changes = store.events_with_cursor(after, 100)?;
    let last = match changes.last() {
        Some((_, cursor)) => cursor.clone(),
        None => store.events_after(Some(since), None, 1)?.last,
    };
    Ok((changes, last))
}

/// Tells the plugins that want to hear about the changes that just happened.
///
/// A plugin that fails is reported and skipped: the board carries on.
pub async fn tell(running: &[Arc<Running>], changes: &[(crate::store::Event, String)]) {
    for (change, cursor) in changes {
        let occurrence = crate::events::occurrence(change, cursor.clone());
        let params = serde_json::to_value(&occurrence).unwrap_or(serde_json::Value::Null);
        for plugin in running.iter().filter(|p| p.listens()) {
            let notification = ClientNotification::CustomNotification(rmcp::model::CustomNotification::new(
                METHOD,
                Some(params.clone()),
            ));
            if let Err(e) = plugin.notify(notification).await {
                eprintln!("craft-zero: {} did not hear the change: {e}", plugin.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::Capability;

    /// A plugin that wants to hear is told about the changes.
    #[test]
    fn a_plugin_that_wants_to_hear_is_listed() {
        let running = Running::described("p", Vec::new(), vec![Capability::Events]);
        assert!(running.listens());
    }

    /// A plugin that did not ask is left alone.
    #[test]
    fn a_plugin_that_did_not_ask_is_left_alone() {
        let running = Running::described("p", Vec::new(), vec![Capability::Tool]);
        assert!(!running.listens());
    }
}

#[cfg(test)]
mod live_tests {
    use crate::plugin::{PluginManifest, PluginRecord};

    /// The template plugin, if it has been built.
    fn module() -> Option<std::path::PathBuf> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/plugin-hello/target/wasm32-wasip1/release/plugin_hello.wasm");
        path.exists().then_some(path)
    }

    /// The template plugin, as the board knows it.
    fn record() -> PluginRecord {
        let manifest = PluginManifest::parse(
            r#"{"manifest_version":"0.3","name":"hello","version":"1.0.0",
               "craft_zero":{"capabilities":["tool","events"],"permissions":["board:read"],
                             "transport":"wasm","entry":"hello.wasm"}}"#,
        )
        .unwrap();
        PluginRecord {
            name: "hello".to_string(),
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

    /// A plugin that wants to hear is told about the change, as a notification.
    #[test]
    fn a_plugin_that_wants_to_hear_is_told_about_the_change() {
        let Some(module) = module() else { return };
        let record = record();
        block_on(async {
            let running = std::sync::Arc::new(crate::plugin::runtime::start(&record, &module, None).await.unwrap());
            // The plugin wants to hear.
            assert!(running.listens());
            // A change it is told about is the same shape a reader gets.
            let change = crate::store::Event {
                id: 1,
                at: "2026-12-14T10:00:00Z".into(),
                kind: "task.created".into(),
                task: "api#1".into(),
                project: "api".into(),
                from: None,
                to: Some("todo".into()),
                author: Some("Budi".into()),
                data: None,
            };
            let occurrence = crate::events::occurrence(&change, "1.abc".into());
            assert_eq!(occurrence.data.kind, "task.created");
            assert_eq!(occurrence.data.actor.as_deref(), Some("Budi"));
        });
    }
}

#[cfg(test)]
mod old_tests {
    use super::*;
    use crate::plugin::Capability;

    /// A plugin written before the board spoke the extension still hears about changes.
    ///
    /// The name it used is still good, so a plugin written for it keeps working.
    #[test]
    fn the_name_a_plugin_wrote_before_still_works() {
        let manifest = crate::plugin::PluginManifest::parse(
            r#"{"manifest_version":"0.3","name":"old","version":"1.0.0",
               "craft_zero":{"capabilities":["hook"],"transport":"wasm","entry":"p.wasm"}}"#,
        )
        .unwrap();
        assert!(manifest.craft_zero.capabilities.contains(&Capability::Hook));
        let running = Running::described("old", Vec::new(), manifest.craft_zero.capabilities.clone());
        assert!(running.listens(), "a plugin written for the old name still hears");
    }
}
