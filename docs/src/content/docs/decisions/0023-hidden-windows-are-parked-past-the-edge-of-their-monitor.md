---
title: "23. Hidden windows are parked past the edge of their monitor"
---

**Status:** Accepted · 2026-12-09

## Context

UDSpace has its own workspaces, and the windows of a workspace that is not shown must be out of sight. macOS offers hiding a whole application and minimizing a window; both change what the user sees elsewhere (the Dock, the application switcher) and both animate. Neither hides one window quietly.

## Decision

- A hidden window is **parked**: moved almost completely past an edge of the monitor it is on, with one point left on that monitor.
- The spot is the first of these that is free: past the bottom-right corner, past the bottom-left corner, beside the right edge, beside the left edge. Beside an edge the window is raised so that it does not reach below its monitor.
- macOS does not always let a window go as low as asked and may keep it higher on the same side. A corner therefore counts as free only when no other monitor is beside that side at any height, and none is below.
- The backend remembers the frame the window had. Showing it again returns it there, unless the core orders another frame at the same time.
- While a window is parked, the backend does not report where it is.
- Before UDSpace ends, by quitting or by a signal, every parked window is brought back. UDSpace waits at most 1.5 seconds for applications to do so.

## Consequences

- Hiding and showing a workspace costs one move per window and is not animated.
- A parked window still exists for macOS: it appears in the application switcher and in the overview of all windows.
- One point of a parked window stays on its monitor. It is on the outermost row or column of pixels.
- macOS remembers where a window was when its application quits, and an application that quits while its window is parked, such as Calculator, opens it there again. The core therefore puts a floating window that appears or is shown again out of sight, showing on no monitor by more than one point, at the centre of the monitor of its workspace at its own size.
- If UDSpace crashes, parked windows stay parked until UDSpace is started again or they are moved by hand. Recovery after a crash is planned separately.
- With monitors on every side of one monitor there may be no spot that overlaps none of them; the bottom-right corner is used then.
