<p align="center">
  <a href="https://github.com/A-L-L-A-H/craft-core/actions/workflows/ci.yml"><img src="https://github.com/A-L-L-A-H/craft-core/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="README.id.md">Bahasa Indonesia</a>
</p>

**CraftCore** is a work board in your browser and an MCP server in one 5.4 MB program, so you and your coding agents work on the same tasks. No account, no server, no setup.

- **the board**, in your browser, for you;
- **MCP**, for your agents: they take tasks, move cards, comment;
- **the `craft-core` command**, for the terminal and scripts.

## Install

```sh
curl -LsSf https://github.com/A-L-L-A-H/craft-core/releases/latest/download/craft-core-installer.sh | sh
```

Windows: `powershell -ExecutionPolicy Bypass -c "irm https://github.com/A-L-L-A-H/craft-core/releases/latest/download/craft-core-installer.ps1 | iex"`. The installer puts the program in `~/.cargo/bin`.

## Start

```sh
craft-core
```

The board opens at http://localhost:4242. The first run creates `~/craft-core`. `n` for a new task, `/` or `⌘K` to search, `f` to filter, `⌘↵` to save.

## The board

- `craft-core add "Fix the login redirect"` adds a task to the project of the folder's git repo; `-p api` picks the project.
- Select tasks with `⌘`-click or a drag, then move, tag or delete them together. The list icon shows them as rows, to sort and group.
- Mark a task Human and agents leave it to you. Priority runs P0 to P3, higher first, no priority counting as P2.
- Move a task to another project and its number stays: `api#12` becomes `web#12`.
- Images, URLs and `[name](file:///path)` links work in a task.
- Backlog and Closed columns, on in Settings. Backlog holds ideas agents leave alone; Closed holds tasks that won't be done, keeping their comments.
- A task can wait on others. `next_task` skips it until they're done.

## Agents

```sh
craft-core connect
```

Adds CraftCore to Claude Code, Codex and Gemini CLI. Or by hand:

```sh
claude mcp add craft-core --scope user -- craft-core mcp
codex mcp add craft-core -- craft-core mcp
gemini mcp add --scope user craft-core craft-core mcp
```

Other clients: run `craft-core mcp`, or use the board at `http://localhost:4242/mcp`.

Then ask: *"take the next task from craft-core and do it."* The agent finds the project from its repo's git remote, moves the card to `doing`, comments as it works, and on `review` says how to resume.

One `update_task` call moves a task and saves its `comment`, or saves neither. To you: `status: "review"` with `escalated: true`. To another agent: `status: "todo"` with the comment.

Tools: `list_projects`, `list_tasks`, `next_task`, `get_task`, `create_task`, `update_task`, `comment`.

## Filter and search

The board's filter (`f`), search (`/`) and the agents' `filter` take the same words: `tag:`, `status:`, `project:`, `title:`, `description:`, `url:`, `comment:`, `id:`, `comments:`, `images:`, `created:`, `updated:`, `priority:`, `is:human`, `is:waiting`, `is:escalated`, `has:`, `no:`.

Every part must match. `-` negates: `tag:billing -status:done`. Anything else is plain text; use quotes for a phrase.

## Plugins

A plugin adds to the board without changing it: a plugin is an MCP server, so its tools show up in an agent's list like the board's own, and a plugin can bring a column of its own.

A local plugin runs as a WebAssembly module, so it needs [wasmtime](https://wasmtime.dev) on your `PATH`. The board runs each one in its own process, so a plugin that hangs cannot take the board with it.

```sh
craft-core plugin search                      # what the marketplace has
craft-core plugin install <folder or name>    # install one
craft-core plugin list                        # what is installed
craft-core plugin remove <name>
```

A local plugin is a WebAssembly module run by `wasmtime` in its own process, so one that hangs cannot take the board with it. The board asks what a plugin wants before installing it, and shows it in Settings → Plugins.

Plugins come from a marketplace: a plain file of JSON listing each one with a signature over its module. The board checks the signature and pins the publisher's key, so a marketplace that is tampered with cannot hand the board a plugin that passes.

To write one, see [docs/PLUGIN-AUTHORING.md](docs/PLUGIN-AUTHORING.md) and the template in `templates/plugin-hello`.

## Several computers

**Share live:** `craft-core share on` on one computer, `craft-core join <address>` on the others. Everyone sees the same tasks. No logins: share only on a network you trust. A Pi can keep the board with `craft-core service install`.

**Sync:** a private git repo you own keeps the board in step between machines. Set it in Settings, or `craft-core sync --repo <url>`.

## React to changes

`GET /api/events` reports board changes as they happen. It answers `{"events": [], "last": "41.9f3c…"}`; keep `last` as a cursor, and `?since=<last>&wait=25` answers as soon as something changes, or after 25 seconds. Each event has `id`, `at`, `kind` (`task.created`, `task.moved`, `task.updated`, `task.deleted`, `comment.added`), `task` like `api#12`, `project`, and where it applies `from`, `to` and `author`. A reply with `"reset": true` means the cursor is gone; read the board again and go on from `last`.

## Commands

`craft-core` starts the board (`--port`, `--no-open`), `craft-core mcp` is the MCP server for agents, and `craft-core connect` adds CraftCore to the coding agents installed here.

`craft-core add "<title>"` adds a task (`-p`, `-d`, `--tags`, `--priority`, `--status`, `--waits-on`, `--human`).

`craft-core share on`/`off` shares the board on your network, `craft-core join <ip>`/`leave` uses a board another computer shares, `craft-core sync` commits and pulls or pushes (`--repo`, `--keep-local`, `--keep-remote`), `craft-core export` prints the board (`-f json`, `-p`, `-o`), `craft-core service install`/`uninstall` keeps it running at login, `craft-core update` installs the latest release, `craft-core init` creates the data folder.

Every command takes `--home <dir>`.

## Settings

The board is in `~/craft-core/craft-core.db`, settings in `config.toml`. Use another folder with `--home` or `CRAFT_CORE_HOME`.

```toml
port = 4242
listen = "127.0.0.1"   # sharing opens it to your network; "0.0.0.0" keeps it open
mcp_http = true        # MCP at /mcp
editor = "/usr/local/bin/cursor"   # opens file:/// links
hosts = ["board.example.ts.net"]   # a reverse proxy serving the board here
```

On the board: task properties to show or hide, language (English, Bahasa Indonesia), theme, notifications, release notes.

## Credits

CraftCore grew out of [kanzo](https://github.com/emanuele-em/kanzo), by Emanuele Micheletti. The board, the MCP server and the whole approach are his work; this repository is a rebrand and a cleanup of it.

## License

[AGPL-3.0](LICENSE): use it, change it and share it; if you offer a changed version over a network, share its source too.

<sub>mcp-name: io.github.A-L-L-A-H/craft-core</sub>
