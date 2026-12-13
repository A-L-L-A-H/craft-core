# Writing a plugin

A plugin is an MCP server. The board starts it, asks what tools it has, and calls them; the
tools show up in an agent's list like the board's own. A plugin can also bring a column of its
own to the board.

The board runs a local plugin as a WebAssembly module, in its own process, so a plugin that hangs
or eats memory cannot take the board with it. A remote plugin is an MCP server somewhere else,
reached over HTTP.

## A plugin that says hello

Copy `templates/plugin-hello` and build it:

```sh
cd templates/plugin-hello
cargo build --release --target wasm32-wasip1
```

The module lands in `target/wasm32-wasip1/release/plugin_hello.wasm`. Put it beside a manifest
and install the folder:

```sh
craft-zero plugin install path/to/plugin-hello
```

The plugin speaks MCP over its standard input and output, one JSON-RPC message per line. It
answers three things:

- `initialize` — the version the board asked for, and what the plugin can do.
- `tools/list` — the tools it offers, each with a JSON Schema for its arguments.
- `tools/call` — what a tool says.

The template writes all three by hand, so a plugin needs no library and no async runtime. That
keeps the module small: the template's is about 100 KB.

## The manifest

The manifest says what the plugin adds and what it wants. It lives beside the module, named
`plugin.json`:

```jsonc
{
  "manifest_version": "0.3",
  "name": "github-sync",
  "version": "1.0.0",
  "description": "Sync tasks with GitHub issues",
  "author": { "name": "Someone", "url": "https://example.com" },
  "craft_zero": {
    "capabilities": ["tool"],
    "permissions": ["board:read", "board:write", { "net": ["api.github.com"] }],
    "transport": "wasm",
    "entry": "github-sync.wasm",
    "column_title": "In review"
  },
  "user_config": {
    "github_token": { "type": "string", "sensitive": true, "required": true }
  }
}
```

**Capabilities.** `tool` adds tools an agent can call. `column` adds a column to the board; the
title it gives shows in place of the column's name. `hook` and `view` are described below.

**Permissions.** What the plugin asks for, which the board shows before an install:

| Permission | What it means |
| --- | --- |
| `board:read` | Read the board's tasks and projects |
| `board:write` | Change the board's tasks and projects |
| `{ "net": ["api.github.com"] }` | Reach the network, to the named hosts only |
| `{ "fs": "/some/folder" }` | See that folder on this computer |

**Transport.** `wasm` for a module the board runs, `remote` for an MCP server somewhere else.

**Values the user gives.** `user_config` names the settings the plugin needs. A `sensitive` one
is a secret: the board keeps it out of the manifest and out of the board's export.

## Permissions and the sandbox

The board enforces what the plugin may do, not the plugin itself.

- **The board's own data** goes through the host, not through the plugin's filesystem. A plugin
  that wants the board reads and writes it through the board's API, and only when the manifest
  asked for `board:read` or `board:write`.
- **The network** is limited to the hosts the manifest named. A plugin that asks for nothing
  cannot reach anything.
- **The filesystem** is limited to the folders the manifest named.
- **Time and memory** are bounded: a call that takes too long is stopped, and the plugin's
  process dies with it.

## Hearing about changes

A plugin with the `hook` capability hears what happens on the board. The board keeps a record of
every change, and calls the plugin after each one it has not heard about yet.

A hook is a tool of the plugin, named after the kind of change: `on_task_created`, `on_task_moved`,
`on_task_updated`, `on_task_deleted`, `on_comment_added`. The board calls the tool that matches the
change, with the event as its argument:

```json
{ "event": { "kind": "task.moved", "task": "api#12", "project": "api",
             "from": "todo", "to": "doing", "at": "2026-12-13T09:00:00Z" } }
```

The board calls the plugin **after** the change is saved, never inside the same transaction. A
plugin that is slow, or that fails, holds up only itself: the board carries on, and the plugin hears
the next change when it is ready. A plugin that offers no tool for a kind of change simply does not
hear about it.

## Showing a panel

A plugin with the `view` capability shows a panel of its own in the sidebar, under the projects.
The board asks the plugin for it, and shows what it says.

The tool is called `view`, and it answers with JSON:

```json
{ "title": "GitHub", "text": "3 issues open",
  "action": "open", "arguments": { "repo": "acme/api" } }
```

`title` is the panel's name, `text` what it says under it, and `action` the name of an action the
button in the panel runs. When the button is pressed, the board calls `view` again with the action
in the arguments, and shows what the plugin says then. A plugin that answers with plain text
instead of JSON has it shown as it is.

## Publishing

The marketplace is a plain file of JSON, so a publisher can put one anywhere. To publish:

```sh
tools/publish-plugin.sh <plugin folder> <private key.pem>
```

The script signs the module with a P-256 key, copies the module and its manifest into
`registry/artifacts/`, and writes the entry to add to `registry/index.json`.

The signature is over the module's digest. The board checks the digest and the signature before
it keeps a plugin, and pins the publisher's key the first time it sees it. A publisher whose key
changed is refused, until `craft-zero plugin trust <name> --reset` says otherwise. So a
marketplace that is broken or tampered with cannot hand the board a plugin that passes.

## What a plugin cannot do

- It cannot see the board's database file, only what the board hands it.
- It cannot change the host's settings, or start other programs.
- It cannot outlive the board: the board kills it when it stops.

The plugin runs third-party code on the user's computer, so the board asks before an install and
shows what the plugin wants. A plugin from a publisher you have not used before is marked
untrusted until you say otherwise.
