<p align="center">
  <a href="https://github.com/A-L-L-A-H/craft-zero/actions/workflows/ci.yml"><img src="https://github.com/A-L-L-A-H/craft-zero/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="README.id.md">Bahasa Indonesia</a>
</p>

**CraftZero** is a work board in your browser and an MCP server in one 6.5 MB program, so you and your coding agents work on the same tasks. Zero accounts, zero servers, zero setup: one binary, and the board is yours.

- **the board**, in your browser, for you;
- **MCP**, for your agents: they take tasks, move cards, comment;
- **the `craft-zero` command**, for the terminal and scripts.

## Install

```sh
curl -LsSf https://github.com/A-L-L-A-H/craft-zero/releases/latest/download/craft-zero-installer.sh | sh
```

Windows: `powershell -ExecutionPolicy Bypass -c "irm https://github.com/A-L-L-A-H/craft-zero/releases/latest/download/craft-zero-installer.ps1 | iex"`. The installer puts the program in `~/.cargo/bin`.

The releases also carry a plain binary for every platform, and the checksums for them, under [releases](https://github.com/A-L-L-A-H/craft-zero/releases/latest).

## Start

```sh
craft-zero
```

The board opens at http://localhost:4242. The first run creates `~/craft-zero`. `n` for a new task, `/` or `⌘K` to search, `f` to filter, `⌘↵` to save.

## The board

- `craft-zero add "Fix the login redirect"` adds a task to the project of the folder's git repo; `-p api` picks the project.
- Select tasks with `⌘`-click or a drag, then move, tag or delete them together. The list icon shows them as rows, to sort and group.
- Mark a task Human and agents leave it to you. Priority runs P0 to P3, higher first, no priority counting as P2.
- Move a task to another project and its number stays: `api#12` becomes `web#12`.
- Images, URLs and `[name](file:///path)` links work in a task.
- Backlog and Closed columns, on in Settings. Backlog holds ideas agents leave alone; Closed holds tasks that won't be done, keeping their comments.
- A task can wait on others. `next_task` skips it until they're done.

## Agents

```sh
craft-zero connect
```

Adds CraftZero to Claude Code, Codex and Gemini CLI. Or by hand:

```sh
claude mcp add craft-zero --scope user -- craft-zero mcp
codex mcp add craft-zero -- craft-zero mcp
gemini mcp add --scope user craft-zero craft-zero mcp
```

Other clients: run `craft-zero mcp`, or use the board at `http://localhost:4242/mcp`.

Then ask: *"take the next task from craft-zero and do it."* The agent finds the project from its repo's git remote, moves the card to `doing`, comments as it works, and on `review` says how to resume.

One `update_task` call moves a task and saves its `comment`, or saves neither. To you: `status: "review"` with `escalated: true`. To another agent: `status: "todo"` with the comment.

Tools: `list_projects`, `list_tasks`, `next_task`, `get_task`, `create_task`, `update_task`, `comment`.

## Filter and search

The board's filter (`f`), search (`/`) and the agents' `filter` take the same words: `tag:`, `status:`, `project:`, `title:`, `description:`, `url:`, `comment:`, `id:`, `comments:`, `images:`, `created:`, `updated:`, `priority:`, `is:human`, `is:waiting`, `is:escalated`, `has:`, `no:`.

Every part must match. `-` negates: `tag:billing -status:done`. Anything else is plain text; use quotes for a phrase.

## Plugins

A plugin adds to the board without changing it. A plugin is an MCP server, so its tools show up in an agent's list like the board's own, and it can bring a column, a panel in the sidebar, or a hearing of what changes.

A local plugin is a WebAssembly module run by [wasmtime](https://wasmtime.dev) in its own process, so one that hangs cannot take the board with it. It needs wasmtime on your `PATH`.

```sh
craft-zero plugin search                      # what the marketplace has
craft-zero plugin install <folder or name>    # install one
craft-zero plugin list                        # what is installed
craft-zero plugin remove <name>
```

The board asks what a plugin wants before installing it, and shows it in Settings → Plugins.

Plugins come from a marketplace: a plain file of JSON listing each one with a signature over its module. The board checks the signature and pins the publisher's key, so a marketplace that is tampered with cannot hand the board a plugin that passes.

A plugin runs sandboxed, and the sandbox is the permission the manifest asked for. The board
holds one gate and every path through it: a plugin that asked for nothing gets nothing. It
cannot see the board unless the manifest said `board:read`, change it unless it said
`board:write`, reach the network unless it named the hosts, or see a folder unless it named
one. The check comes before the act, so a plugin that may not write a task never gets one
written.

A plugin can also bring a field of its own — a column every task holds — and the board's
own shape is kept in the board rather than in the program, so a field a plugin brings is read
and written like any other.

And who someone is is a plugin's business too. The board keeps no passwords and asks a
plugin that says it may judge; with no such plugin the board is open, as it has always been.

To write one, see [docs/PLUGIN-AUTHORING.md](docs/PLUGIN-AUTHORING.md) and the templates in
`templates/plugin-hello`, `templates/plugin-hang` and `templates/plugin-auth`.

## Several computers

**Share live:** `craft-zero share on` on one computer, `craft-zero join <address>` on the others. Everyone sees the same tasks. No logins: share only on a network you trust. A Pi can keep the board with `craft-zero service install`.

**Sync:** a private git repo you own keeps the board in step between machines. Set it in Settings, or `craft-zero sync --repo <url>`.

## React to changes

The board speaks the MCP Events extension, so an agent can ask it what changed the standard
way: `events/list` says what kinds of change there are, and `events/poll` says what changed
since the reader's last look. The cursor is opaque — the board makes it and the reader sends
it back — and a cursor the board no longer has is not an error: the answer says
`"truncated": true` and the reader reads the board again.

Each change carries what happened: `kind` (`task.created`, `task.moved`, `task.updated`,
`task.deleted`, `comment.added`), `task` like `api#12`, `project`, and where it applies
`from`, `to`, and `actor` — who did it.

`GET /api/events` reports the same changes for a service that does not speak MCP. It
answers `{"events": [], "last": "41.9f3c…"}`; keep `last` as a cursor, and
`?since=<last>&wait=25` answers as soon as something changes, or after 25 seconds. A reply
with `"reset": true` means the cursor is gone; read the board again and go on from `last`.

## Commands

`craft-zero` starts the board (`--port`, `--no-open`), `craft-zero mcp` is the MCP server for agents, and `craft-zero connect` adds CraftZero to the coding agents installed here.

`craft-zero add "<title>"` adds a task (`-p`, `-d`, `--tags`, `--priority`, `--status`, `--waits-on`, `--human`).

`craft-zero share on`/`off` shares the board on your network, `craft-zero join <ip>`/`leave` uses a board another computer shares, `craft-zero sync` commits and pulls or pushes (`--repo`, `--keep-local`, `--keep-remote`), `craft-zero export` prints the board (`-f json`, `-p`, `-o`), `craft-zero service install`/`uninstall` keeps it running at login, `craft-zero update` installs the latest release, `craft-zero init` creates the data folder.

Every command takes `--home <dir>`.

## Settings

The board is in `~/craft-zero/craft-zero.db`, settings in `config.toml`. Use another folder with `--home` or `CRAFT_ZERO_HOME`.

```toml
port = 4242
listen = "127.0.0.1"   # sharing opens it to your network; "0.0.0.0" keeps it open
mcp_http = true        # MCP at /mcp
editor = "/usr/local/bin/cursor"   # opens file:/// links
hosts = ["board.example.ts.net"]   # a reverse proxy serving the board here
```

On the board: task properties to show or hide, language (English, Bahasa Indonesia), theme, notifications, release notes.

## Credits

CraftZero grew out of [kanzo](https://github.com/emanuele-em/kanzo), by Emanuele Micheletti. The board, the MCP server and the whole approach are his work; this repository is a rebrand and a cleanup of it.

## License

[AGPL-3.0](LICENSE): use it, change it and share it; if you offer a changed version over a network, share its source too.

<sub>mcp-name: io.github.A-L-L-A-H/craft-zero</sub>
