## 1.5.0

### New features

- **The board speaks the MCP Events extension.** An agent that speaks MCP can ask what changed the standard way: `events/list` says what kinds of change there are, and `events/poll` says what changed since the reader's last look. The cursor is opaque, and a cursor the board no longer has is not an error — the answer says the reader missed something, and the reader reads the board again.
- **Every change says who made it.** Not only comments: a task that was made, moved, changed or removed says who did it. "Who moved this task" has an answer.
- **A plugin hears about changes the standard way too.** A plugin that says it wants to hear is told with a notification, in the same shape the extension gives any other reader. The way of its own — a tool named after each kind of change — is gone.

## 1.4.1

### Fixes

- **A field can be set when the task is made.** A task could hold a field a plugin brought, but only after it was made: the new task's own fields were dropped on the floor.

## 1.4.0

### New features

- **A plugin can bring a field.** A plugin says it brings a field, the board makes the column, and every task can hold it. The board reads and writes it like any other, an agent sets it with a tool, and it can be looked for and turned off in Settings.
- **The board's shape is kept in the board.** The tables and columns are read when the board runs, not known by the program. A board made before this still opens: its tables are already there, and only the record of them was missing.
- **A plugin can say who someone is.** The board keeps no passwords and knows no way to tell who is asking. It asks a plugin that says it may judge, and what it says is what the board believes. With no such plugin the board is open, the board it has always been.

### Fixes

- **The change counter is kept by the host now**, in the same transaction as the change, so a table the board does not know about needs no trigger.

## 1.3.0

### New features

- **A plugin reads and writes the board.** A plugin asks the host a question over the same connection the board uses to call its tools, and the host answers: the board's tasks and projects, read and changed, right there. A plugin that asks to write a task writes the board the person is looking at.
- **A plugin reaches the network, but only where it was allowed to.** A plugin has no network of its own — the host fetches for it, and only for the hosts the manifest named. An address that names a private network is refused whatever the manifest says.
- **A plugin sees only the folder it was given.** The folder the manifest named is opened for the plugin, and nothing else. A plugin that named no folder sees no folder at all.
- **A plugin that hangs is stopped and started again.** Its process is killed with the call that waited for it, and the plugin is started again, so the next call finds it running.

### Fixes

- **The permissions are enforced now.** `board:read`, `board:write`, `net` and `fs` were shown before an install but never checked. There is one gate now, and every path a plugin has to the outside goes through it. The check comes before the act, so a plugin that may not write a task never gets one written.
- **The memory a plugin may use is bounded.** A module that would grow past 64 MiB is refused when it starts.

## 1.2.0

### New features

- **A plugin can hear what changes.** A plugin with the `hook` capability is told about every change on the board, through a tool named after the kind of change. The board calls it after the change is saved, so a plugin that is slow holds up only itself.
- **A plugin can show a panel.** A plugin with the `view` capability gets a panel of its own in the sidebar. The board asks the plugin for it, and the button in the panel asks it again.
- **The board is now CraftZero.** The program, the crate, the repository and the marketplace moved together, so `craft-zero` is what you type and what you download. A board made before the rename stays where it is: the old folder and its database are still found.

### Credits

CraftZero grew out of [kanzo](https://github.com/emanuele-em/kanzo), by Emanuele Micheletti, and was renamed from CraftCore. This release is a rebrand and a cleanup of it.
