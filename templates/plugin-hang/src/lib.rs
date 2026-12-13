//! A plugin that never answers, to see what the board does.
//!
//! A plugin runs in its own process, so one that hangs cannot take the board with it: the
//! board stops waiting, kills the process, and starts the plugin again for the next call.
//!
//! Build it with:
//!
//! ```sh
//! cargo build --release --target wasm32-wasip1
//! ```
//!
//! and install it with `craft-zero plugin install plugin-hang.wasm`.

use std::io::{Read, Write};

use serde_json::{json, Value};

/// The tools this plugin offers. The `hang` tool never answers.
fn tools() -> Value {
    json!([
        {
            "name": "hang",
            "description": "Never answers. The board stops waiting and starts the plugin again.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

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
                    "serverInfo": { "name": "plugin-hang", "version": "0.1.0" }
                })
            }
            Some("tools/list") => json!({ "tools": tools(), "resultType": "complete" }),
            // The tool is called, and nothing comes back. The board stops waiting.
            Some("tools/call") => {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
            }
            _ => {
                let _ = writeln!(
                    output,
                    "{}",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": "This plugin has no such method." }
                    })
                );
                let _ = output.flush();
                continue;
            }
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
