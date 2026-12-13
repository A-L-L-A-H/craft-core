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
keeps the module small: the template's is about 120 KB.

The template also shows how a plugin asks the board something, which is described below. The
standard input and the standard output are held once, by the loop that reads the board's
messages; a tool that asks the board a question writes to that same output and reads the
answer from that same input, so there is one lock on each and not two.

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
title it gives shows in place of the column's name. `field` brings a field of the plugin's own,
which every task can hold. `events` and `view` are described below.

**Permissions.** What the plugin asks for, which the board shows before an install:

| Permission | What it means |
| --- | --- |
| `board:read` | Read the board's tasks and projects |
| `board:write` | Change the board's tasks and projects |
| `{ "net": ["api.github.com"] }` | Reach the network, to the named hosts only |
| `{ "fs": "/some/folder" }` | See that folder on this computer |
| `auth:judge` | Say who someone is, when the board asks |

A host may be named exactly, or with a leading `*.` for the hosts under it:
`{ "net": ["*.gitlab.com"] }`.

`board:read` and `board:write` are separate. A plugin that may write asks for both: writing
implies reading nothing by itself.

**Transport.** `wasm` for a module the board runs, `remote` for an MCP server somewhere else.

**Values the user gives.** `user_config` names the settings the plugin needs. A `sensitive` one
is a secret: the board keeps it out of the manifest and out of the board's export.

## Permissions and the sandbox

The board enforces what the plugin may do, not the plugin itself. There is one place a
permission is checked, and every path a plugin has to the outside goes through it: a plugin
that asked for nothing gets nothing.

- **The board's own data** goes through the host, not through the plugin's filesystem. A plugin
  that wants the board reads and writes it through the board's API, and only when the manifest
  asked for `board:read` or `board:write`.
- **The network** is limited to the hosts the manifest named. A plugin that asks for nothing
  cannot reach anything.
- **The filesystem** is limited to the folders the manifest named.
- **Time and memory** are bounded: a call that takes too long is stopped, and the plugin's
  process dies with it.

The check comes **before** the act, never after. A plugin that may not write a task never gets
one written, even for a moment.

### The board

A plugin reads and writes the board by asking the host, over the same connection the board
uses to call the plugin's tools. The plugin sends a `craft-zero/board` request and waits for
the answer:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "craft-zero/board",
  "params": { "action": "list_tasks", "project": "api" } }
```

The answer carries the projects or the tasks, in the fields a plugin acts on:

```json
{ "message": "3 tasks.",
  "tasks": [ { "key": "api#12", "title": "Ship it", "status": "todo",
               "project": "api", "tags": ["bug"], "comments": 2 } ] }
```

The actions are:

| Action | What it does | Needs |
| --- | --- | --- |
| `list_projects` | The projects the board has | `board:read` |
| `list_tasks` | The tasks in a project, or in all of them | `board:read` |
| `get_task` | One task, by its key | `board:read` |
| `create_task` | A new task | `board:write` |
| `update_task` | A change to a task | `board:write` |
| `comment` | A comment on a task | `board:write` |
| `delete_task` | A task removed | `board:write` |

`board:write` does not open the board for reading on its own: a plugin that may write asks
for both.

A plugin that asks for nothing gets an error that says so, and the plugin can pass that on
rather than inventing an answer.

### The network

A plugin has no network of its own. `wasmtime` gives a WebAssembly module no sockets at
all, so the only way out is to ask the host, which fetches the page itself:

```json
{ "jsonrpc": "2.0", "id": 2, "method": "craft-zero/http",
  "params": { "method": "get", "url": "https://api.github.com/repos/acme/api/issues" } }
```

The host checks the host the address names against the manifest's `net` list before it
fetches anything. A host that is not named is not reached. The list may name a host exactly
or with a leading `*.` for the hosts under it:

```jsonc
{ "net": ["api.github.com", "*.gitlab.com"] }
```

Two things are worth knowing. The host sees every request the plugin makes, so a plugin that
may reach a host can learn what is on it. And the rule is by host, not by path: a plugin
allowed to reach `api.github.com` can reach any address that host answers for, including one
that redirects elsewhere.

An address that names a private network is refused whatever the manifest says, so a plugin
cannot reach the computer's own network and the things behind it.

### The filesystem

A plugin that has an `fs` permission sees that folder and no other. The board opens the
folder when it starts the plugin, and `wasmtime` opens nothing else: a plugin that named no
folder sees no folder at all.

The folder is opened under a name of its own (`/plugin/0`, `/plugin/1`), so a plugin cannot
guess a path it was not given.

A plugin that wants a file the board holds can ask for it, and the host checks the same rule
again:

```json
{ "jsonrpc": "2.0", "id": 3, "method": "craft-zero/file",
  "params": { "path": "/some/folder/report.json" } }
```

The path is compared as a path, so `..` cannot walk out of the folder, and it is resolved
before it is read, so a symbolic link cannot step outside either.

### Time and memory

A call that takes more than 30 seconds is stopped, and the plugin's process is killed with
it. The plugin is started again afterwards, so the next call finds it running: a plugin that
hangs costs one call and nothing else.

The time a call may take is set with `CRAFT_ZERO_PLUGIN_TIMEOUT`, in seconds, from 1 to
3600. It is 30 by default.

The memory a plugin may use is bounded: the board refuses to start a plugin whose module
would grow past 64 MiB.

The `wasmtime` command line has no limit that resets per call — `-W fuel` and `-W timeout`
both count for the whole life of the process, so neither can bound a single call of a
long-lived plugin. The board's own timeout is what stops a call that takes too long.

The template in `templates/plugin-hang` is a plugin that never answers, so you can see this
for yourself.

## Bringing a field

A plugin can bring a field of its own: a column every task can hold. The board makes the
column when the plugin is installed, and reads and writes it like any other.

The plugin names its fields in the manifest:

```jsonc
{
  "manifest_version": "0.3",
  "name": "crm",
  "version": "1.0.0",
  "craft_zero": {
    "capabilities": ["field"],
    "permissions": ["board:read", "board:write"],
    "transport": "wasm",
    "entry": "crm.wasm",
    "fields": { "customer_id": "text" }
  }
}
```

The field's name on the board is the plugin's name and the field's, joined by an
underscore: `crm_customer_id`. Two plugins can therefore have a field of the same name
without taking each other's place.

An agent sets a field with the board's `set_field` tool:

```json
{ "id": "api#12", "field": "crm_customer_id", "value": "acme" }
```

A field can be looked for like any other column (`crm_customer_id:acme`) and can be turned
off in Settings like any other property.

A field stays when the plugin is taken away: the tasks that hold it still do, and a plugin
that is installed again finds it already there. A field a plugin does not bring is not
written to — the board refuses a name it does not know.

## Being the one who says who someone is

The board keeps no passwords and knows no way to tell who is asking. It asks: a plugin that
says it may judge who someone is is asked, and what it says is what the board believes.

So a board with no such plugin is open — the board it has always been, on a computer you
trust, with nobody to log in. A plugin that judges turns the board into one with a door, and
the plugin holds the key.

The plugin needs the `auth:judge` permission, so an ordinary plugin cannot take the place
of the one that holds the key:

```jsonc
{
  "manifest_version": "0.3",
  "name": "auth",
  "version": "1.0.0",
  "craft_zero": {
    "capabilities": ["tool"],
    "permissions": ["auth:judge"],
    "transport": "wasm",
    "entry": "auth.wasm"
  }
}
```

The board asks with `craft-zero/auth`, and the token the client sent:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "craft-zero/auth",
  "params": { "token": "let-me-in" } }
```

The plugin answers with who the person is, or that the token means nobody:

```json
{ "ok": true, "name": "Budi", "role": "editor" }
```

```json
{ "ok": false }
```

What the board does with the answer:

- A request whose token the plugin does not recognise is refused with `403`.
- A comment is from whoever the board believes is asking.
- The page and what it needs to load stay open, so a browser can load the board and ask
  for the key.

A plugin that does not answer, or answers in a way the board cannot read, means nobody:
the board does not guess.

The token reaches the plugin in the `Authorization` header (`Bearer <token>`) or in
`x-craft-zero-token`. The template in `templates/plugin-auth` is a plugin that judges, so
this can be seen.

## Hearing about changes

A plugin with the `events` capability hears what happens on the board. The board keeps a record of
every change, and tells the plugin about each one it has not heard yet.

The board tells it with a notification, `craft-zero/events`, whose body is the same shape the MCP
Events extension gives any other reader:

```json
{ "eventId": "7", "name": "board.changed", "timestamp": "2026-12-14T09:00:00Z",
  "data": { "kind": "task.moved", "task": "api#12", "project": "api",
            "from": "todo", "to": "doing", "actor": "claude-code" },
  "cursor": "7.9f3c" }
```

`data.kind` says what happened: `task.created`, `task.moved`, `task.updated`, `task.deleted` or
`comment.added`. `data.actor` says who did it — a person, or the name of the agent that acted.

A plugin that hears about changes answers the notification and does not answer it again: it has no
id, so there is nothing to reply to. The plugin reads the board's input in the same loop it reads
the board's questions in, and writes what it says where a person can see it:

```rust
if method == "craft-zero/events" {
    let change = &request["params"];
    let kind = change["data"]["kind"].as_str().unwrap_or_default();
    let task = change["data"]["task"].as_str().unwrap_or_default();
    eprintln!("plugin-hello: {task} {kind}");
    return None;  // a notification has no answer
}
```

The board tells the plugin **after** the change is saved, never inside the same transaction. A
plugin that is slow, or that fails, holds up only itself: the board carries on, and the plugin hears
the next change when it is ready.

A plugin that was not running when something happened did not hear it. The board does not make up
for that: it tells a plugin what happened from the moment the plugin started. A plugin that wants
the whole history asks the board for it, the same way any other reader does — see below.

## Asking the board what changed

The board speaks the MCP Events extension, so anything that speaks MCP can ask it what
changed. This is how an agent hears about the board, and how a plugin that wants the whole
history gets it.

The board says what kinds of change there are:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "events/list", "params": {} }
```

```json
{ "events": [ { "name": "board.changed", "description": "Something changed on the board",
                "delivery": ["poll"],
                "inputSchema": { "type": "object", "properties": {
                  "kind": { "type": "string" },
                  "project": { "type": "string" } } },
                "payloadSchema": { "type": "object", "required": ["kind", "task", "project"] } } ] }
```

And a reader asks what changed since its last look:

```json
{ "jsonrpc": "2.0", "id": 2, "method": "events/poll",
  "params": { "name": "board.changed", "cursor": null } }
```

The answer is the changes, and a cursor to go on from:

```json
{ "events": [ { "eventId": "7", "name": "board.changed", "timestamp": "2026-12-14T09:00:00Z",
                "data": { "kind": "task.moved", "task": "api#12", "project": "api",
                          "from": "todo", "to": "doing", "actor": "claude-code" },
                "cursor": "7.9f3c" } ],
  "cursor": "7.9f3c", "truncated": false, "hasMore": false, "nextPollMs": 2000 }
```

Three things about the cursor:

- It is **opaque**. The board made it and the reader sends it back without knowing what it
  means. A reader that reads it, or writes one of its own, is guessing.
- A reader that sends **no cursor** starts from now: nothing is replayed, and the answer
  carries a fresh cursor to go on from.
- A cursor that names something the board no longer has is **not an error**. The answer says
  `truncated: true` — the reader missed something — and goes on from where the board can. The
  reader reads the board again if that matters.

`maxEvents` caps the batch. When there is more beyond it, the answer says `hasMore: true` and
the reader asks again at once. `nextPollMs` is how long to wait when there is nothing more
now.

A reader can ask for one kind of change, or one project:

```json
{ "method": "events/poll",
  "params": { "name": "board.changed", "cursor": "7.9f3c",
              "arguments": { "kind": "task.moved", "project": "api" } } }
```

The board's own endpoint, `GET /api/events?since=<cursor>&wait=25`, answers in the same shape
for a service that does not speak MCP.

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
- It cannot reach the network on its own: `wasmtime` gives a WebAssembly module no sockets,
  so every request goes through the host, which checks it against the manifest's list.
- It cannot see a folder the manifest did not name, and it cannot walk out of one with `..`
  or through a symbolic link.
- It cannot outlive the board: the board kills it when it stops.

The plugin runs third-party code on the user's computer, so the board asks before an install and
shows what the plugin wants. A plugin from a publisher you have not used before is marked
untrusted until you say otherwise.
