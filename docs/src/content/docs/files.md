---
title: "Files"
---

Every file UDSpace reads or writes.

| File | Read | Written | What it is |
| --- | --- | --- | --- |
| `~/.config/udspace/udspace.toml` | at start and after every save | only by **Open config** in the menu-bar icon, when there is no file yet | Your [configuration](../configuration/). |
| `~/.local/state/udspace/layout.json` | at start | on macOS three seconds after the layout changes and when UDSpace ends; on Linux right after each change | The layout, so that a restart keeps it. |
| `/tmp/udspace-<uid>.sock` | | while UDSpace runs | The socket the [command line](../cli/) talks to. |
| `~/.config/systemd/user/udspace.service` and its link in `graphical-session.target.wants` | | when UDSpace starts and when the config is reloaded, if `start-at-login` changed them; removed when it is `false`. One UDSpace did not write is left alone | Linux only: the systemd user service that starts UDSpace with your session; see [Starting with the session](../linux/#starting-with-the-session). |
| `$XDG_RUNTIME_DIR/udspace/shell.sock` | | while UDSpace runs | Linux only: the socket the GNOME Shell extension connects to. |
| `~/.local/state/udspace/gnome-shortcuts.json` | when the GNOME Shell extension is turned on | when you turn a GNOME shortcut off, and when one is turned off or given back | Linux only: the GNOME shortcuts you chose to turn off while UDSpace runs; see [Shortcut conflicts](../linux/#shortcut-conflicts). |

When `XDG_CONFIG_HOME`, `XDG_STATE_HOME` or `XDG_RUNTIME_DIR` is set to an absolute path, the
config, the layout and the socket are under that directory instead: `udspace/udspace.toml`,
`udspace/layout.json` and `udspace.sock`. The systemd unit follows `XDG_CONFIG_HOME` too:
`systemd/user/udspace.service`.

## The saved layout

When UDSpace starts, it puts every window back where the file says: the workspace, the place
in the tiling tree, the size, and whether the window floats. Each monitor shows the workspace
it showed before.

Windows get new identifiers when UDSpace starts, so a window is found again by its
application and title. A window with a new title takes a free place of its application. A
window that was opened in the meantime joins the focused workspace, as any new window does.

On Linux a window keeps its identifier while GNOME Shell runs, so a restart of UDSpace finds
every window again. Logging out ends every application, and GNOME does not open them again, so
after a login there are no windows of the last session to put back. What comes back is the
workspaces: each monitor shows the workspace it showed before, and each workspace is shown on the
monitor it belonged to. The windows you open afterwards go where your
[window rules](../window-rules/) put them, and the others to the focused workspace.

On Linux the file is written right after each change, a few at a time when they come quickly.
A change made in the last moment before UDSpace is killed can be lost.

The layout is rebuilt once, from the windows that exist when UDSpace starts. A window that an
application opens later is a new window.

To start with a fresh layout, quit UDSpace and delete the file. A file that is damaged or was
written by an incompatible version is not used; UDSpace says so on its error output and
starts as if there were no file.
