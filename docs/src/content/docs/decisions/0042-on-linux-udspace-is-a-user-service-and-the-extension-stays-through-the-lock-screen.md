---
title: "42. On Linux UDSpace is a user service and the extension stays through the lock screen"
---

**Status:** Accepted · 2026-12-11

## Context

On GNOME UDSpace is two parts: the UDSpace process and a shell extension (see
[decision 38](../0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/)). The
process must start with the session of the user and end with it, and no window may stay hidden
when either part is gone.

These moments of a session can break that:

- **Login.** Something must start UDSpace. On macOS the setting `start-at-login` puts the
  application on the list of login items. Ubuntu starts the programs of a session as systemd user
  units, and its GNOME session starts `graphical-session.target` once the shell runs.
- **Screen lock.** GNOME disables an extension when the screen locks unless the extension names
  the lock screen in its session modes, and enables it again after the unlock. Disabled, the
  extension shows every window it hid and gives back every key combination; enabled, UDSpace
  hides and binds them all again.
- **A restart of the shell.** On Wayland the shell is the display server. Tried in the test
  session on Ubuntu 24.04 and 26.04: when the shell ends, every application ends with it, the
  X11 ones too, because Xwayland belongs to the shell. A UDSpace that keeps running meets a shell
  with no window. There is no layout left to keep.
- **Logout.** It ends every application as well, and GNOME does not open them again at the next
  login.
- **A restart of UDSpace.** The windows and their numbers survive it. Without a saved layout every
  window lands on the focused workspace.

## Decision

- UDSpace on Linux is a systemd user service, `udspace.service`, part of
  `graphical-session.target`: it starts once the session has started and stops when it ends.
  After a fault it starts again in two seconds; after **Quit** in the menu it does not.
- `start-at-login` enables the service. UDSpace writes the unit itself, with the path of the
  program that runs, to `systemd/user/udspace.service` in the config directory, links it into
  `graphical-session.target.wants`, and asks systemd to read its units again without waiting for
  it. Turned off, the link and the unit are removed. A unit at that place that UDSpace did not
  write is left alone. The setting is applied when UDSpace starts and when the config is
  reloaded, and not while the config file cannot be used, since the built-in config is not what
  the user asked for.
- The extension names the lock screen in its session modes and stays enabled while the screen
  is locked: every window stays where it is, and none is shown behind the lock screen and hidden
  again after it. While the screen is locked the top-bar icon is hidden. Key bindings and the
  pointer are read in the normal mode of the shell only, so they do not act on the lock screen.
- The layout is kept on Linux as on macOS (see
  [decision 32](../0032-the-layout-is-kept-in-a-file-and-windows-are-found-by-application-and-title/)),
  in the same file. It is written three seconds after it changes, at once when the extension goes
  away, and when UDSpace ends. Nothing is written before the first snapshot of the extension, so
  a UDSpace that never met the extension does not overwrite the layout of the last run.
- When UDSpace stops, for any reason, its socket closes and the extension shows every window it
  hid and gives back every key combination. This needs nothing from the UDSpace process, so a
  crash or `systemctl --user stop udspace` leaves every window usable.

## Consequences

- A session needs no setup beyond `start-at-login = true`. A `.deb` package can ship the
  program and the extension; the unit is written by UDSpace for the path it runs from.
- A program that was replaced while it ran, as by an update, writes the unit for its path
  without the ` (deleted)` Linux adds.
- An extension that stays enabled while the screen is locked must hide what it draws there; the
  icon is its only drawing.
- A layout change in the three seconds before UDSpace is killed is lost: UDSpace does not catch
  the signal that ends it, and the extension still shows every window.
- A restart of UDSpace within a session puts every window back on its workspace and monitor.
  After a logout or a restart of the shell there are no windows to put back: the layout is built
  only from windows that are open when UDSpace meets the extension, and new windows go where any
  new window goes.
- The lock screen has not been tried yet: the test session has none. What is decided for it here
  follows the documentation of GNOME and must be checked in a real session.
