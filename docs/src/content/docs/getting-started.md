---
title: "Getting started"
---

From nothing to a setup of your own in five steps. These steps are for macOS; on Ubuntu, follow
[Linux](../linux/#set-it-up), which has the same steps for GNOME.

## 1. Install and start

```sh
brew install --cask vasylherman/tap/udspace
open -a UDSpace
```

On the first start UDSpace asks for one permission of macOS and waits until you grant it;
[Install](../install/#first-start) shows where the switch is. After that your open windows are
arranged side by side, and the menu bar shows `1`: the name of the active workspace.

A few settings of macOS remove the sliding desktop, make Mission Control readable and hide the Dock:
[Recommended macOS settings](../install/#recommended-macos-settings).

## 2. Try the built-in keys

Until you write a config, UDSpace uses a built-in one. `alt` is the Option key.

| Keys | What happens |
| --- | --- |
| `alt-h` `alt-j` `alt-k` `alt-l` | Focus the window to the left, below, above, to the right. |
| `alt-shift-h` `alt-shift-j` `alt-shift-k` `alt-shift-l` | Move the focused window that way. |
| `alt-minus` `alt-equal` | Shrink or grow the focused window. |
| `alt-slash` | Tiles layout; press again to turn it. |
| `alt-comma` | Accordion layout; press again to turn it. |
| `alt-1` … `alt-9` | Switch to workspace 1 … 9. |
| `alt-shift-1` … `alt-shift-9` | Send the focused window to workspace 1 … 9. |
| `alt-tab` | Go back to the workspace you came from. |
| `alt-shift-tab` | Move the workspace to the next monitor. |
| `alt-shift-semicolon` | Enter the `service` mode. The menu bar shows `1 · service`. |

In the `service` mode one key does one thing and returns to the `main` mode: `esc` reloads the
config, `r` resets the layout of the workspace, `f` makes the focused window float or tiles it
again, `backspace` closes every other window of the workspace.

A window on a workspace that is not shown is out of sight, not closed. Switch to its workspace
and it is back.

## 3. Write your config

Click the menu-bar icon and choose **Open config**. The first time, UDSpace writes the built-in
config to `~/.config/udspace/udspace.toml` and opens it in your text editor, so that you start
from something that works.

A file of your own replaces the built-in config as a whole: bindings you leave out do not
exist. This small config is a complete one:

```toml
config-version = 2
start-at-login = true

[gaps]
    inner.horizontal = 8
    inner.vertical =   8
    outer.left =       8
    outer.bottom =     8
    outer.top =        8
    outer.right =      8

[mode.main.binding]
    alt-h = 'focus left'
    alt-j = 'focus down'
    alt-k = 'focus up'
    alt-l = 'focus right'

    alt-shift-h = 'move left'
    alt-shift-j = 'move down'
    alt-shift-k = 'move up'
    alt-shift-l = 'move right'

    alt-f = 'fullscreen'
    alt-slash = 'layout tiles horizontal vertical'
    alt-comma = 'layout accordion horizontal vertical'

    alt-1 = 'workspace 1'
    alt-2 = 'workspace 2'
    alt-3 = 'workspace 3'
    alt-shift-1 = 'move-node-to-workspace 1'
    alt-shift-2 = 'move-node-to-workspace 2'
    alt-shift-3 = 'move-node-to-workspace 3'

    alt-tab = 'workspace-back-and-forth'

# Mail always opens on workspace 3.
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace 3'
```

## 4. Save, and look at the menu bar

UDSpace loads the file about a second after you save it. When the file has a problem, the
config that was running stays, and the menu bar shows `!`. This command prints every problem
with its line and column:

```sh
udspace --check-config
```

## 5. Make it yours

- [Configuration](../configuration/) lists every setting, how bindings and modes work, and the
  names of the keys.
- [Commands](../commands/) lists what a binding can run.
- [Window rules](../window-rules/) send applications to their workspaces and decide which
  windows float.
- [Multiple monitors](../monitors/) pins workspaces to monitors.
- [Command line](../cli/) runs commands and asks questions from a terminal or a script.
- When something does not work, see [Troubleshooting](../troubleshooting/).
