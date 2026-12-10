---
title: "Menu-bar icon"
---

UDSpace shows a short text in the menu bar, next to the clock.

| Text | Meaning |
| --- | --- |
| `1` | The active workspace is `1`. |
| `*1 \| 4` | With several monitors: the workspace each monitor shows, from left to right. The star marks the active one. |
| `1 · resize` | The active binding mode is `resize`. The `main` mode is not shown. |
| `1 !` | There is something to read at the top of the menu. |
| `off` | UDSpace is not arranging windows. |

## The menu

Click the text to open the menu.

- **Messages**, when there are any, are the first lines: a config that could not be reloaded,
  key bindings macOS refused, an application that has locked keyboard input, or a start at
  login that macOS wants you to allow first. See
  [When a binding does not work](../configuration/#when-a-binding-does-not-work).
- **Workspace lines** list the active workspace and every workspace that has windows. Choose one
  to switch to it.
- **Stop arranging windows** brings every window back into sight, switches the key bindings off
  and leaves windows where you put them. **Arrange windows again** restores the layout and the
  key bindings. Use it when UDSpace is in the way, for example while sharing your screen.
- **Reload config** reads the config file again.
- **Open config** opens the config file in your text editor. When there is no file yet, UDSpace
  first writes one with the built-in config, so that you have something to edit.
- **Open documentation** opens this site.
- **Quit UDSpace** brings every window back into sight and ends UDSpace.
