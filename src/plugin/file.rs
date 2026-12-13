//! Letting a plugin read a file, and nothing else.
//!
//! A plugin that has a `fs` permission may see the folder the manifest named: `wasmtime`
//! opens it, and the plugin reads it itself. This is for the rest — a plugin that wants a
//! file the board holds, or a file outside the folder it was given, has to ask the host, and
//! the host checks the same rule again before it reads anything.
//!
//! The rule is the manifest's: the file asked for has to be inside a folder the plugin may
//! see. The path is compared as a path, so `..` cannot walk out of the folder, and a path
//! that names a symlink is resolved before the check, so a link cannot be used to step
//! outside either.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::PluginManifest;

/// The method a plugin sends to read a file.
pub const METHOD: &str = "craft-zero/file";

/// How large a file may be. The board reads a file into memory, so a big one is refused
/// rather than filling it.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// What a plugin asks the host to read.
#[derive(Debug, Clone, Deserialize)]
pub struct Ask {
    /// The path to read, on this computer.
    pub path: String,
}

/// What the host read.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    /// What happened, in words a person can read.
    pub message: String,
    /// The file's text.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Reads a file for a plugin, if the plugin's manifest allows it.
///
/// The check comes first: a plugin that named no folder is refused before anything is read.
pub fn read(manifest: &PluginManifest, params: &serde_json::Value) -> Result<Answer, String> {
    let Ok(ask) = serde_json::from_value::<Ask>(params.clone()) else {
        return Err("this request does not say what it wants".to_string());
    };
    let path = PathBuf::from(ask.path.trim());
    // The gate: the path asked for, checked against the folders the plugin may see.
    if !manifest.sees(&path) {
        return Err(format!("this plugin may not see {}", path.display()));
    }
    // The path is resolved before it is read, so a link cannot step outside the folder the
    // plugin was given.
    let real = std::fs::canonicalize(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if !manifest.sees(&real) {
        return Err(format!("this plugin may not see {}", path.display()));
    }
    let meta = std::fs::metadata(&real).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("{} is too large for the board to read", path.display()));
    }
    let bytes = std::fs::read(&real).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(Answer { message: format!("Read {}.", path.display()), text })
}
