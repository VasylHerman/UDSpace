---
title: "Multiple monitors"
---

Each monitor shows exactly one workspace at a time. A workspace belongs to one monitor, and you
can move it to another.

- `workspace <name>` shows the workspace on the monitor it belongs to and moves focus there.
- `move-workspace-to-monitor --wrap-around next` moves the focused workspace to the next monitor.
- `summon-workspace <name>` brings a workspace to the monitor you are on.
- `focus-monitor` and `move-node-to-monitor` move focus or a window between monitors.

A workspace belongs to the monitor you last put it on. A workspace you open for the first time
appears on the monitor you are on. A workspace that is empty and not shown stops existing, unless
it is listed in `persistent-workspaces`. A new window joins the focused workspace; a floating one
that its application opens on another monitor is centred on the monitor of that workspace.

## Pinning workspaces to monitors

```toml
[workspace-to-monitor-force-assignment]
    1 = 'main'
    2 = 'secondary'
    C = ['built-in', 'main']
```

A value is a monitor description, or a list tried in order. A description is `main`, `secondary`,
`built-in`, a number counted from the left starting at 1, or a regular expression matched against
the monitor name; the expression ignores case and may match any part of the name.

While its monitor is connected, a pinned workspace never appears on another monitor:
`move-workspace-to-monitor` and `summon-workspace` refuse to move it and say why. `secondary`
means the monitor that is not main when exactly two are connected.

## Gaps per monitor

Any gap value can be a list that picks a value per monitor, with a default last:

```toml
[gaps]
    outer.top = [{ monitor.built-in = 3 }, 12]
```

## Windows in full screen

A window in the full screen of macOS belongs to its workspace like any other window:

- `workspace <name>` with its workspace shows the window in full screen. Switching to another
  workspace on that monitor leaves it, also when the other workspace is empty.
- `workspace <name>` with the workspace that is focused already switches between the window in
  full screen and the other windows of the workspace, there and back. Several windows in full
  screen get focus one after another before the other windows do again.
- `move-workspace-to-monitor`, `summon-workspace` and `move-node-to-monitor` take the window to
  the other monitor, and it is in full screen there. macOS shows the window leaving and entering
  full screen, which takes about two seconds.
- UDSpace finds such windows when it starts, and each one is on the workspace it was on before.
- When the window leaves full screen, it returns to its place in the layout.

## On GNOME

A workspace that is not shown has its windows minimized, and switching the workspace of one
monitor leaves the other monitors alone. [Linux](../linux/#workspaces-on-gnome) explains how
this fits with the window switcher, the overview and GNOME's own workspaces.

## When a monitor is unplugged

Its workspaces keep their windows and can be opened on a remaining monitor. The workspace you were
looking at moves there right away. When the monitor is plugged back in, its workspaces return to
it, and it shows the workspace it showed before.

Monitors are recognized by an identifier from the system, not by position, so rearranging them
moves no workspace. Two monitors of the same model have different identifiers.
`udspace list-monitors --json` shows the identifier of each monitor.
