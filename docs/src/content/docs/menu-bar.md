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
| ⏸ | The pause symbol: UDSpace is paused and does not arrange windows. It follows the light and the dark menu bar. |

## The menu

Click the text to open the menu.

- **The status line** at the top shows the version and what UDSpace is doing:
  `UDSpace 0.0.44 · arranging`, `· paused` while it is paused, or `· mode resize` while a
  binding mode other than `main` is active. Choose it to open the release of that version on
  GitHub in your browser, where its changes are listed.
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
- **Pause** brings every window back into sight, switches the key bindings off and leaves
  windows where you put them. **Resume** restores the layout and the key bindings. Use it when
  UDSpace is in the way, for example while sharing your screen.
- **Reload config** reads the config file again.
- **Open config** opens the config file in your text editor. When there is no file yet, UDSpace
  first writes one with the built-in config, so that you have something to edit.
- **Open documentation** opens this site.
- **Report a problem…** opens a new issue of UDSpace on GitHub in your browser, filled in with
  what is needed to reproduce a problem: the version of UDSpace and of macOS, each monitor with
  its size and the workspace it shows, the messages in the menu, and the windows of the shown
  workspaces with their application identifier, workspace, frame and whether each is a dialog,
  floats or is in the full screen of macOS. Window titles are left out: they hold file names and
  other private text, and your home folder is written as `~`. Add what happened under **Steps**,
  **Expected** and **Actual**, read the rest, and press **Submit**: nothing is sent before that.
  When it does not all fit in one address, the list of windows is cut first, then the messages
  are shortened, and the issue says so.
- **Quit UDSpace** brings every window back into sight and ends UDSpace.

## The message panel

A small rounded panel at the top centre of the monitor that has focus, just below the menu bar,
confirms what you did. It shows one line for about two seconds and fades:

| Message | When |
| --- | --- |
| `Config reloaded` | The config was read again, by a key, by **Reload config** or because you saved the file. |
| `Config has problems: line 3: …` | The config was read again and has problems; the first one is shown and the running config stays. The menu lists the message too. |
| `Paused` | You chose **Pause**. |
| `Resumed` | You chose **Resume**. |
| `Window rules applied: 3 windows changed` | `run-callback on-window-detected` ran the window rules again, and a rule moved or changed that many windows; `Window rules applied: nothing to change` when every window was already in place. |

A new message replaces the one that is showing. The panel never takes focus and lets clicks
through to what is under it, and no window moves when it appears or goes. To switch it off, set
`show-message-panel = false` in the [config](../configuration/#settings).

## In the top bar of GNOME

On Ubuntu the same icon sits in the top bar, on the right, and shows the same text, with the
pause symbol of GNOME while UDSpace is paused. The menu has the same lines, with these
differences:

- A workspace line opens its submenu inside the menu, and the line itself cannot be chosen:
  choose **Show workspace** in it to switch to the workspace.
- **Pause** shows every window UDSpace hid and gives every key combination back to GNOME.
  **Resume** restores the layout and the key bindings.
- **Open config** opens the config file in the application GNOME opens text files with, and
  **Open documentation** opens this site in your browser.
- The status line opens the release of the version in your browser as well.
- **Report a problem…** names the distribution of Linux instead of macOS.
- **Quit UDSpace** ends UDSpace; every window it hid is shown again.
- The messages are a config that could not be loaded or reloaded. Key combinations GNOME keeps
  for itself are told in a notification instead; see
  [Shortcut conflicts](../linux/#shortcut-conflicts).
- A menu that is open while something changes keeps what it showed until you close it; the text
  in the top bar changes at once.

While UDSpace is not running, the icon shows `UD`, dimmed, and its menu says that the extension
waits for UDSpace to start, or why UDSpace refused it, such as an extension of another release.
