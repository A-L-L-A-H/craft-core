//! A plugin that says hello, to start from.
//!
//! A plugin is an MCP server: the board starts it, asks what tools it has, and calls them.
//! This one speaks MCP over its standard input and output, which is what the board reads.
//! Each line is one JSON-RPC message.
//!
//! Build it with:
//!
//! ```sh
//! cargo build --release --target wasm32-wasip1
//! ```
//!
//! and install it with `craft-zero plugin install plugin-hello.wasm`.
//!
//! The board also answers questions a plugin asks it, over the same connection. A plugin
//! sends `craft-zero/board` to read the board, and `craft-zero/http` to reach the network;
//! the board answers only if the plugin's manifest asked for it.
//!
//! The standard input and the standard output are held once, by the loop that reads the
//! board's messages. A tool that asks the board a question writes to that same output and
//! reads the answer from that same input, so there is one lock on each and not two.
//!
//! The lines are read by hand, one byte at a time, rather than through a buffered reader. A
//! buffered reader would keep its own lock on the input, and a tool that asks the board a
//! question while the loop is reading would ask for that lock a second time.

use std::io::{Read, Write};

use serde_json::{json, Value};

/// The method the board answers questions about itself with.
const BOARD: &str = "craft-zero/board";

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
            "name": "board",
            "description": "Ask the board what tasks it has. Needs the board:read permission.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "description": "What to ask for: list_projects, list_tasks or get_task.",
                        "default": "list_tasks"
                    },
                    "id": { "type": "string", "description": "A task's key, like api#12." }
                }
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

/// Asks the board a question and waits for its answer.
///
/// The board answers only if the plugin's manifest asked for the board. When it did not, the
/// answer says so, and the plugin says that instead of pretending.
fn ask_board(
    arguments: &Value,
    input: &mut std::io::StdinLock<'static>,
    output: &mut std::io::StdoutLock<'static>,
) -> String {
    let action = arguments["action"].as_str().unwrap_or("list_tasks");
    let mut request = json!({ "action": action });
    if let Some(id) = arguments["id"].as_str() {
        request["id"] = json!(id);
    }
    match ask(BOARD, request, input, output) {
        Some(answer) => match answer.get("error") {
            // The board refused, and said why.
            Some(error) => error["message"].as_str().unwrap_or("the board refused").to_string(),
            None => answer["result"].to_string(),
        },
        None => "the board did not answer".to_string(),
    }
}

/// Sends a request to the board and reads its answer.
///
/// The board reads one message per line from the plugin's output, and writes its answers
/// the same way. A request carries an id, so the answer can be told from a reply.
fn ask(
    method: &str,
    params: Value,
    input: &mut std::io::StdinLock<'static>,
    output: &mut std::io::StdoutLock<'static>,
) -> Option<Value> {
    // The ids of the requests this plugin has sent, so an answer can be told from a reply.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);

    let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let _ = writeln!(output, "{request}");
    let _ = output.flush();

    // The lines are read by hand, so the input is never locked twice.
    loop {
        let Some(line) = read_line(input) else { return None };
        let Ok(reply) = serde_json::from_str::<Value>(line.trim()) else { continue };
        // Only the answer to this request is wanted; anything else is left for the caller.
        if reply.get("id").and_then(|i| i.as_u64()) == Some(id) {
            return Some(reply);
        }
    }
}

/// Reads one line from the input, without a newline.
///
/// The bytes are read one at a time, so nothing is left over for the next line and the
/// input is never locked twice.
fn read_line(input: &mut std::io::StdinLock<'static>) -> Option<String> {
    let mut line = String::new();
    let mut byte = [0u8; 1];
    loop {
        match input.read(&mut byte) {
            Ok(0) | Err(_) => return if line.is_empty() { None } else { Some(line) },
            Ok(_) => {}
        }
        if byte[0] == b'\n' {
            return Some(line);
        }
        // A line that is not text is not a message; skip it rather than fail.
        line.push(byte[0] as char);
    }
}

/// Answers the board's message, if this plugin has something to say about it.
fn answer(
    request: &Value,
    input: &mut std::io::StdinLock<'static>,
    output: &mut std::io::StdoutLock<'static>,
) -> Option<Value> {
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
            let text = if name == "board" {
                ask_board(arguments, input, output)
            } else {
                call(name, arguments)
            };
            json!({
                "content": [{ "type": "text", "text": text }],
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
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    loop {
        let Some(line) = read_line(&mut input) else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(reply) = answer(&request, &mut input, &mut output) {
            let _ = writeln!(output, "{reply}");
            let _ = output.flush();
        }
    }
}
