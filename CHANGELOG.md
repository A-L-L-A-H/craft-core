## 1.2.0

### New features

- **A plugin can hear what changes.** A plugin with the `hook` capability is told about every change on the board, through a tool named after the kind of change. The board calls it after the change is saved, so a plugin that is slow holds up only itself.
- **A plugin can show a panel.** A plugin with the `view` capability gets a panel of its own in the sidebar. The board asks the plugin for it, and the button in the panel asks it again.
- **The board is now CraftZero.** The program, the crate, the repository and the marketplace moved together, so `craft-zero` is what you type and what you download. A board made before the rename stays where it is: the old folder and its database are still found.

### Credits

CraftZero grew out of [kanzo](https://github.com/emanuele-em/kanzo), by Emanuele Micheletti, and was renamed from CraftCore. This release is a rebrand and a cleanup of it.
