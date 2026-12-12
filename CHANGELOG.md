## 0.1.0

The first release of CraftCore.

- A board in your browser: projects, columns, task panels, comments, images, filters and search.
- An MCP server for your agents: `craft-core connect` adds it to Claude Code, Codex and Gemini CLI.
- A command for your terminal: `craft-core add` puts a task on the board, `craft-core export` prints it.
- Tasks can wait on others, be marked Human so agents leave them alone, and carry a priority from P0 to P3.
- `GET /api/events` reports board changes as they happen. One board can be shared live across computers, or kept in step through a private git repo.
- The interface is in English and Bahasa Indonesia.

Grew out of [kanzo](https://github.com/emanuele-em/kanzo) by Emanuele Micheletti.
