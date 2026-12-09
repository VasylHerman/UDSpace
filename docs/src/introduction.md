# UDSpace

UDSpace is a keyboard-driven tiling window manager written in Rust.

It arranges windows for you so they never overlap, gives you named workspaces you switch between
instantly, and is controlled from the keyboard through one plain text config file.

> **Status: early development.** The window manager itself is not implemented yet. These docs
> describe the planned v1 and are updated as each part lands. See [Status and roadmap](roadmap.md).

## What v1 does

- Tiles windows in a tree, with two layouts: **tiles** (side by side) and **accordion** (stacked,
  with the neighbours peeking out).
- Named workspaces that are independent of the operating system's own virtual desktops, so
  switching has no animation and no delay.
- Works across multiple monitors: each monitor shows one workspace, and workspaces can be moved
  between monitors.
- Rules that send a new window to a workspace based on the application it belongs to.
- Binding modes, so one key can mean different things in different modes.
- A menu-bar icon that shows the current workspace and mode.
- Keeps your layout across a restart and across locking the screen.

## Platforms

| Platform | State |
| --- | --- |
| macOS (Apple silicon and Intel) | v1 target |
| Linux (Ubuntu Desktop, GNOME on Wayland) | planned, see [Linux](linux.md) |

On macOS, UDSpace needs the **Accessibility** permission to move and resize windows. It does not
require disabling System Integrity Protection.
