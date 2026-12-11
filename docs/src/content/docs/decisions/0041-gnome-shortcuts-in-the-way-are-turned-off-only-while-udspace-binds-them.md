---
title: "41. GNOME shortcuts in the way are turned off only while UDSpace binds them"
---

**Status:** Accepted · 2026-12-11

## Context

On GNOME the extension takes the key combinations of UDSpace from the shell (see
[decision 38](../0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/)). The shell
refuses a combination it uses itself, such as `alt-tab`, which switches applications. A
combination that the settings service holds, such as the one that locks the screen, is not
refused, and then both act on it. The reference config collides with two shortcuts of a fresh
Ubuntu 24.04 and 26.04: `alt-tab` and `alt-shift-tab`.

The user should not have to find the shortcut in the keyboard settings, and should get it back
when UDSpace is gone. The shortcuts are settings of the user, kept by GNOME across sessions.

## Decision

- The extension reads the shortcuts of GNOME from the settings: those of the window manager, of
  the shell, of the settings service with its custom shortcuts, and of the dock and the tiling of
  Ubuntu when they are installed. A combination the shell refused, and a combination a shortcut
  of the settings service holds, is told to the user in a notification with the name the
  keyboard settings show, once per collision while the extension is enabled. A refused
  combination that no setting holds is told as taken by GNOME Shell or another extension.
- The notification offers to turn the shortcuts off. Turning one off removes only the
  accelerators of that combination from it, so `Super+Tab` keeps switching applications when
  `alt-tab` goes to UDSpace.
- The choice of the user is kept in `$XDG_STATE_HOME/udspace/gnome-shortcuts.json`. A chosen
  shortcut is turned off when UDSpace, connected, first binds its combination, and every
  shortcut turned off is given back when the connection ends or the extension is disabled. A
  shortcut is not given back at a change of mode, which would write the settings on every
  change.
- The shortcuts turned off now are in the file too. The shell can end without disabling the
  extension, and the next enable gives them back first.
- Giving back restores the value the shortcut had before when only what UDSpace removed is
  missing; when the user changed it meanwhile, the removed accelerators are added to the value
  the user has.
- The shell takes a change of the settings on a later turn of its main loop, so a combination
  refused because of a shortcut just turned off is asked for again 0.25 s later, and only then
  told to the user.
- The file and the settings can hold anything, so a place read from either is checked before
  settings are made for it: a schema with a path of its own is used without a path, and a
  schema without one only with a path that starts and ends with `/` and has no empty part.
  Made from another place, the settings throw, report a critical error or read and write a key
  at the wrong place. A file entry that is not well formed is left out when the file is read,
  and a custom shortcut at a path that is not well formed is left out when the shortcuts are
  read.
- Nothing is taken before the choices are read: a `bind_keys` that comes first waits for them,
  so a shortcut the user turned off before is turned off first and its collision is not told
  again.
- The extension takes a combination for the normal mode of the shell only: not in the overview,
  not while a menu or a dialog of the shell is open.

## Consequences

- The keyboard settings of GNOME show the shortcut without the combination while UDSpace runs.
- A choice lasts until the file is deleted while the extension is off: the extension reads it
  when it is enabled and writes it again from what it holds. The shortcut is still given back
  every time UDSpace stops.
- A user who turns the extension off gets every shortcut back. GNOME also disables the extension
  while the screen is locked, which gives them back until it is unlocked.
