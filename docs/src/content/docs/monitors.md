---
title: "Multiple monitors"
---

Each monitor shows exactly one workspace at a time. A workspace belongs to one monitor, and you
can move it to another.

- `workspace <name>` shows the workspace on the monitor it belongs to and moves focus there.
- `move-workspace-to-monitor --wrap-around next` moves the focused workspace to the next monitor.
- `focus-monitor` and `move-node-to-monitor` move focus or a window between monitors.

## Pinning workspaces to monitors

```toml
[workspace-to-monitor-force-assignment]
    1 = 'main'
    2 = 'secondary'
    C = ['built-in', 'main']
```

A value is a monitor description, or a list tried in order. A description is `main`, `secondary`,
`built-in`, a number counted from the left starting at 1, or a regular expression matched against
the monitor name.

## Gaps per monitor

Any gap value can be a list that picks a value per monitor, with a default last:

```toml
[gaps]
    outer.top = [{ monitor.built-in = 3 }, 12]
```

## When a monitor is unplugged

Its workspaces move to a remaining monitor. When it is plugged back in, they return.
