---
title: "Menu-bar icon"
---

UDSpace shows a short text in the menu bar, next to the clock.

| Text | Meaning |
| --- | --- |
| `1` | The active workspace is `1`. |
| `*1 \| 4` | With several monitors: the workspace each monitor shows, from left to right. The star marks the active one. |
| `1 · resize` | The active binding mode is `resize`. The `main` mode is not shown. |
| `1 !` | There is a message you have not read yet. Open the menu to read it; the `!` goes away. |
| `off` | UDSpace is not arranging windows. |

## The menu

Click the text to open the menu.

- **The status line** at the top shows the version and what UDSpace is doing:
  `UDSpace 0.0.44 · arranging`, `· stopped` while it is switched off, or `· mode resize` while a
  binding mode other than `main` is active. It cannot be chosen.
- **Messages**, when there are any, follow it: a config that could not be reloaded,
  key bindings macOS refused, an application that has locked keyboard input, or a start at
  login that macOS wants you to allow first. See
  [When a binding does not work](../configuration/#when-a-binding-does-not-work). A message
  stays in the menu while it is true; opening the menu marks it as read.
- **Workspace lines** list the active workspace and every workspace that has windows. Each line
  shows the name of the workspace and the applications on it, in the order of their windows. An
  application with several windows is counted, and a long line ends with `…`:

  ```
  ✓ 1     Ghostty, Safari ×2     alt-1
    web   Mail, Calendar         alt-w
  ```

  Choose a line to switch to its workspace. The check mark is the active workspace. At the end of a line is the key that switches to the
  workspace, when the `main` mode binds one to `workspace <name>` alone.
- **With several monitors** the lines are grouped under the name of each monitor, and a dot `•`
  marks the workspace each monitor shows now.
- **Each workspace line also opens a submenu**. Its first line, **Show workspace**, switches to
  the workspace as well. Below it is one line per window, with its application and title; floating windows end
  with `(floating)`, and windows in the full screen of macOS with `(full screen)`. Choose a window to focus it; when its workspace is not shown, UDSpace shows
  it first.
- **Stop arranging windows** brings every window back into sight, switches the key bindings off
  and leaves windows where you put them. **Arrange windows again** restores the layout and the
  key bindings. Use it when UDSpace is in the way, for example while sharing your screen.
- **Reload config** reads the config file again.
- **Open config** opens the config file in your text editor. When there is no file yet, UDSpace
  first writes one with the built-in config, so that you have something to edit.
- **Open documentation** opens this site.
- **Quit UDSpace** brings every window back into sight and ends UDSpace.
