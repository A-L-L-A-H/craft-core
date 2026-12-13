//! Letting a plugin say who someone is.
//!
//! The board does not know what a password is, and it does not keep one. It asks: a plugin
//! that says it judges who someone is is asked, and what it says is what the board
//! believes.
//!
//! So the board is open by default — a board with no such plugin is the board it has
//! always been, on a computer you trust, with nobody to log in. A plugin that judges turns
//! the board into one with a door, and the plugin is what holds the key.
//!
//! The question the board asks is one line: `craft-zero/auth`, with the token the client
//! sent. The answer is who the person is, or that the token means nobody.
//!
//! The board keeps the rule it always had: the host checks that something is what it
//! claims, and the plugin checks what that something may do. A plugin that says it judges
//! is trusted with that by the person who installed it, and nobody else can say so.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::plugin::runtime::Running;

/// The method the board asks a plugin with.
pub const METHOD: &str = "craft-zero/auth";

/// What the board asks.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Ask {
    /// The token the client sent, if it sent one.
    #[serde(default)]
    pub token: String,
}

/// What the plugin answers.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Answer {
    /// True when the token means somebody.
    #[serde(default)]
    pub ok: bool,
    /// Who the person is.
    #[serde(default)]
    pub name: String,
    /// What they may do, if the plugin says.
    #[serde(default)]
    pub role: String,
}

/// Who someone is, as the board believes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The person's name.
    pub name: String,
    /// What they may do, if the plugin said.
    pub role: String,
}

impl Identity {
    /// Nobody: the board does not know who this is.
    pub fn none() -> Self {
        Self { name: String::new(), role: String::new() }
    }

    /// True when the board knows who this is.
    pub fn known(&self) -> bool {
        !self.name.is_empty()
    }
}

/// The plugin that judges who someone is, if there is one.
///
/// The board looks for a plugin that says it may judge, and asks it. A board with no such
/// plugin is open: that is the board it has always been.
pub struct Judge {
    /// The plugin that answers.
    plugin: Arc<Running>,
}

impl Judge {
    /// The judge, if a plugin that may judge is running.
    pub fn find(running: &[Arc<Running>]) -> Option<Judge> {
        running.iter().find(|p| p.judges()).map(|plugin| Judge { plugin: plugin.clone() })
    }

    /// Asks the plugin who the token belongs to.
    ///
    /// A plugin that does not answer, or answers in a way the board cannot read, means
    /// nobody: the board does not guess.
    pub async fn identify(&self, token: &str) -> Identity {
        let Ok(text) = crate::plugin::runtime::ask(&self.plugin, METHOD, Some(ask(token))).await else {
            return Identity::none();
        };
        let Ok(answer) = serde_json::from_value::<Answer>(text) else { return Identity::none() };
        if !answer.ok || answer.name.trim().is_empty() {
            return Identity::none();
        }
        Identity { name: answer.name.trim().to_string(), role: answer.role.trim().to_string() }
    }
}

/// The question, as it is sent to the plugin.
fn ask(token: &str) -> serde_json::Map<String, serde_json::Value> {
    let question = Ask { token: token.to_string() };
    serde_json::to_value(question).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_nobody() {
        let none = Identity::none();
        assert!(!none.known());
        assert_eq!(none.name, "");
    }

    #[test]
    fn a_person_is_known_by_their_name() {
        let someone = Identity { name: "Budi".into(), role: "editor".into() };
        assert!(someone.known());
        assert_eq!(someone.name, "Budi");
    }

    /// The question carries the token, so the plugin knows what it is being asked about.
    #[test]
    fn the_question_carries_the_token() {
        let question = ask("secret");
        assert_eq!(question["token"], serde_json::Value::from("secret"));
    }

    /// An answer that says no means nobody.
    #[test]
    fn an_answer_that_says_no_means_nobody() {
        let answer: Answer = serde_json::from_str(r#"{"ok": false}"#).unwrap();
        assert!(!answer.ok);
        assert!(answer.name.is_empty());
    }

    /// An answer without a name is nobody too: a plugin that says yes but says nothing is
    /// not saying who.
    #[test]
    fn an_answer_without_a_name_is_nobody() {
        let answer: Answer = serde_json::from_str(r#"{"ok": true}"#).unwrap();
        assert!(answer.ok);
        assert!(answer.name.is_empty());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::plugin::{PluginManifest, PluginRecord};
    use std::path::{Path, PathBuf};

    /// The plugin that judges, if it has been built.
    fn module() -> Option<PathBuf> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/plugin-auth/target/wasm32-wasip1/release/plugin_auth.wasm");
        path.exists().then_some(path)
    }

    /// The plugin that judges, as the board knows it.
    fn record() -> PluginRecord {
        let manifest = PluginManifest::parse(
            r#"{"manifest_version":"0.3","name":"auth","version":"1.0.0",
               "craft_zero":{"capabilities":["tool"],"permissions":["auth:judge"],
                             "transport":"wasm","entry":"auth.wasm"}}"#,
        )
        .unwrap();
        PluginRecord {
            name: "auth".to_string(),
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

    /// The board asks the plugin who the token belongs to, and believes what it says.
    #[test]
    fn the_board_believes_what_the_plugin_says() {
        let Some(module) = module() else { return };
        let record = record();
        block_on(async {
            let running = std::sync::Arc::new(crate::plugin::runtime::start(&record, &module, None).await.unwrap());
            let judge = Judge::find(std::slice::from_ref(&running)).expect("the plugin judges");
            // The token the plugin knows.
            let someone = judge.identify("let-me-in").await;
            assert!(someone.known());
            assert_eq!(someone.name, "Budi");
            assert_eq!(someone.role, "editor");
            // A token it does not know means nobody.
            let nobody = judge.identify("halat").await;
            assert!(!nobody.known());
        });
    }

    /// A board with no plugin that judges is open: there is nobody to ask.
    #[test]
    fn a_board_with_no_judge_is_open() {
        let running: Vec<Arc<Running>> = Vec::new();
        assert!(Judge::find(&running).is_none());
    }

    /// A plugin that may not judge is not asked, so an ordinary plugin cannot take the
    /// place of the one that holds the key.
    #[test]
    fn a_plugin_that_may_not_judge_is_not_asked() {
        let manifest = PluginManifest::parse(
            r#"{"manifest_version":"0.3","name":"other","version":"1.0.0",
               "craft_zero":{"capabilities":["tool"],"permissions":["board:read"],
                             "transport":"wasm","entry":"p.wasm"}}"#,
        )
        .unwrap();
        let running = vec![Running::described_with(
            "other",
            Vec::new(),
            manifest.craft_zero.capabilities.clone(),
            manifest.craft_zero.permissions.clone(),
        )];
        assert!(!running[0].judges());
        assert!(Judge::find(&running).is_none());
    }
}
