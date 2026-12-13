//! A plugin that says who someone is, to start from.
//!
//! The board does not keep passwords and does not know what one is. It asks: a plugin that
//! says it may judge who someone is is asked, and what it says is what the board believes.
//! So a board with no such plugin is open, the board it has always been.
//!
//! This plugin answers the board's question. The board asks with `craft-zero/auth` and the
//! token the client sent; the answer is who the person is, or that the token means nobody.
//!
//! Build it with:
//!
//! ```sh
//! cargo build --release --target wasm32-wasip1
//! ```
//!
//! and install it with `craft-zero plugin install plugin-auth.wasm`.

use std::io::{Read, Write};

use serde_json::{json, Value};

/// The token this plugin knows, and who it belongs to.
///
/// A real plugin would keep these in the user's settings, or ask a service of its own. This
/// one keeps one, so the way it works can be seen.
const TOKEN: &str = "let-me-in";
const WHO: &str = "Budi";

/// The entry point wasmtime calls. It runs until the board closes the pipe.
#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let mut line = String::new();
    loop {
        line.clear();
        if !read_line(&mut input, &mut line) {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else { continue };
        let Some(id) = request.get("id").cloned() else { continue };
        let result = match request["method"].as_str() {
            Some("initialize") => {
                let asked = request["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18");
                json!({
                    "protocolVersion": asked,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "plugin-auth", "version": "0.1.0" }
                })
            }
            Some("tools/list") => json!({ "tools": [], "resultType": "complete" }),
            // The board's question. It asks who the token belongs to.
            Some("craft-zero/auth") => {
                let token = request["params"]["token"].as_str().unwrap_or_default();
                if token == TOKEN {
                    json!({ "ok": true, "name": WHO, "role": "editor" })
                } else {
                    json!({ "ok": false })
                }
            }
            Some(other) => {
                let _ = writeln!(
                    output,
                    "{}",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": format!("This plugin has no {other}.") }
                    })
                );
                let _ = output.flush();
                continue;
            }
            None => continue,
        };
        let _ = writeln!(output, "{}", json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        let _ = output.flush();
    }
}

/// Reads one line from the input, without a newline.
fn read_line(input: &mut std::io::StdinLock<'static>, line: &mut String) -> bool {
    let mut byte = [0u8; 1];
    loop {
        match input.read(&mut byte) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {}
        }
        if byte[0] == b'\n' {
            return true;
        }
        line.push(byte[0] as char);
    }
}
