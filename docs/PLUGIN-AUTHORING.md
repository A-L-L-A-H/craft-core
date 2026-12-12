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
craft-core plugin install path/to/plugin-hello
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
  "craft_core": {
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
title it gives shows in place of the column's name.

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

## Publishing

The marketplace is a plain file of JSON, so a publisher can put one anywhere. To publish:

```sh
tools/publish-plugin.sh <plugin folder> <private key.pem>
```

The script signs the module with a P-256 key, copies the module and its manifest into
`registry/artifacts/`, and writes the entry to add to `registry/index.json`.

The signature is over the module's digest. The board checks the digest and the signature before
it keeps a plugin, and pins the publisher's key the first time it sees it. A publisher whose key
changed is refused, until `craft-core plugin trust <name> --reset` says otherwise. So a
marketplace that is broken or tampered with cannot hand the board a plugin that passes.

## What a plugin cannot do

- It cannot see the board's database file, only what the board hands it.
- It cannot change the host's settings, or start other programs.
- It cannot outlive the board: the board kills it when it stops.

The plugin runs third-party code on the user's computer, so the board asks before an install and
shows what the plugin wants. A plugin from a publisher you have not used before is marked
untrusted until you say otherwise.
