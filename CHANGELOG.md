## 1.0.0

The first stable release of CraftCore: a work board for humans and coding agents, and a host for plugins.

### New features

- **Plugins.** A plugin is an MCP server, so its tools show up in an agent's list like the board's own, and a plugin can bring a column of its own.
- **A local plugin runs as a WebAssembly module** in its own process, so one that hangs cannot take the board with it.
- **A marketplace.** A plain file of JSON listing plugins, each with a signature over its module. The board checks the signature and pins the publisher's key, so a tampered marketplace cannot hand the board a plugin that passes.
- **Settings → Plugins** shows what each plugin adds and what it wants, and can install, turn off and remove one.
- **The interface is in English and Bahasa Indonesia.**

### Credits

CraftCore grew out of [kanzo](https://github.com/emanuele-em/kanzo), by Emanuele Micheletti. This release is a rebrand and a cleanup of it.
