---
title: "Commands"
---

Commands are what a key binding or a window rule runs. This is the v1 set.

`udspace --list-commands` prints this list, and `udspace <command> --help` describes one command.

## Focus and movement

| Command | What it does |
| --- | --- |
| `focus (left\|down\|up\|right)` | Focus the nearest window in that direction. |
| `move (left\|down\|up\|right)` | Move the focused window in that direction. |
| `swap (left\|down\|up\|right)` | Swap the focused window with its neighbour. |
| `join-with (left\|down\|up\|right)` | Put the focused window and its neighbour in a new container. |
| `split (horizontal\|vertical\|opposite)` | Wrap the focused window in a new container with that orientation. |
| `focus-monitor (left\|down\|up\|right\|next\|prev)` | Focus another monitor. |
| `move-mouse (monitor-lazy-center\|monitor-force-center\|window-lazy-center\|window-force-center)` | Move the mouse pointer to the centre of the focused monitor or window. The lazy forms do nothing when the pointer is already inside it. |

## Size and layout

| Command | What it does |
| --- | --- |
| `resize (smart\|width\|height) (+N\|-N\|N)` | Grow, shrink or set the size of the focused window, in pixels. |
| `balance-sizes` | Give all windows in the workspace equal size. |
| `layout (tiles\|accordion\|horizontal\|vertical\|floating\|tiling)...` | Set the layout. With several names, switch to the one after the current. |
| `fullscreen` | Toggle fullscreen for the focused window inside its workspace. |
| `flatten-workspace-tree` | Reset the workspace to a single flat container. |

## Workspaces and monitors

| Command | What it does |
| --- | --- |
| `workspace <name>` | Switch to a workspace. |
| `workspace-back-and-forth` | Switch to the previously focused workspace. |
| `move-node-to-workspace <name>` | Send the focused window to a workspace. |
| `move-node-to-monitor [--wrap-around] (left\|down\|up\|right\|next\|prev)` | Send the focused window to another monitor. |
| `move-workspace-to-monitor [--wrap-around] (next\|prev)` | Move the focused workspace to another monitor. |
| `summon-workspace <name>` | Bring a workspace to the focused monitor. |

## Windows

| Command | What it does |
| --- | --- |
| `close` | Close the focused window. |
| `close-all-windows-but-current` | Close every other window in the workspace. |

## UDSpace itself

| Command | What it does |
| --- | --- |
| `mode <name>` | Activate a binding mode. |
| `reload-config` | Reload the config file. |
| `run-callback [--for-every-window] on-window-detected` | Run the window rules again, for the focused window or for every window. |
