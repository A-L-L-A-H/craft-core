//! A plugin that says hello, to start from.
//!
//! A plugin is an MCP server: the board starts it, asks what tools it has, and calls them.
//! This one speaks MCP over its standard input and output, which is what the board reads.
//! Each line is one JSON-RPC message.
//!
//! Build it with:
//!
//! ```sh
//! cargo build --release --target wasm32-unknown-unknown
//! ```
//!
//! and install it with `craft-zero plugin install plugin-hello.wasm`.

use std::io::{BufRead, Write};

use serde_json::{json, Value};

/// The tools this plugin offers. The board shows them to agents like its own.
fn tools() -> Value {
    json!([
        {
            "name": "hello",
            "description": "Say hello to someone, and greet them in their language.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Who to greet." }
                },
                "required": ["name"]
            }
        },
        {
            "name": "on_task_created",
            "description": "Called when a task is created.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "event": { "type": "object", "description": "What happened." }
                }
            }
        },
        {
            "name": "on_task_moved",
            "description": "Called when a task moves to another column.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "event": { "type": "object", "description": "What happened." }
                }
            }
        },
        {
            "name": "view",
            "description": "The panel this plugin shows in the sidebar.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

/// Answers one call of the `hello` tool.
fn call(tool: &str, arguments: &Value) -> String {
    match tool {
        "hello" => {
            let name = arguments["name"].as_str().unwrap_or("there");
            format!("Hello, {name}!")
        }
        // The board tells the plugin what changed. A hook answers in text, and the board
        // shows it in the log.
        "on_task_created" | "on_task_moved" => {
            let event = &arguments["event"];
            let task = event["task"].as_str().unwrap_or("a task");
            let to = event["to"].as_str().unwrap_or("");
            let said = format!("{task} moved to {to}");
            // The board keeps what the plugin said, so it is written where a person can see it.
            eprintln!("plugin-hello: {said}");
            said
        }
        // The panel the sidebar shows. The board reads it as JSON.
        "view" => json!({
            "title": "Hello",
            "text": "This panel comes from the plugin.",
            "action": "greet",
            "arguments": { "name": "board" }
        })
        .to_string(),
        other => format!("This plugin has no tool called {other}."),
    }
}

fn answer(request: &Value) -> Option<Value> {
    let method = request["method"].as_str()?;
    let id = request.get("id").cloned();
    // A notification has no id, and the board wants no answer for it.
    let id = id?;
    let result = match method {
        "initialize" => {
            // Answer with the version the board asked for: a server that names another one
            // is refused, and the board never gets to the tools.
            let asked = request["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18");
            json!({
                "protocolVersion": asked,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "plugin-hello", "version": "0.1.0" }
            })
        }
        "tools/list" => json!({ "tools": tools(), "resultType": "complete" }),
        "tools/call" => {
            let name = request["params"]["name"].as_str().unwrap_or_default();
            let arguments = &request["params"]["arguments"];
            json!({
                "content": [{ "type": "text", "text": call(name, arguments) }],
                "isError": false,
                "resultType": "complete"
            })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("This plugin has no {method}.") }
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The entry point wasmtime calls. It runs until the board closes the pipe.
#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    let stdin = std::io::stdin();
    let mut input = std::io::BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(reply) = answer(&request) {
            let _ = writeln!(output, "{reply}");
            let _ = output.flush();
        }
    }
}
