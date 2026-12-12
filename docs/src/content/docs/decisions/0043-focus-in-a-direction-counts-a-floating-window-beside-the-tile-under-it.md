---
title: "43. Focus in a direction counts a floating window beside the tile under it"
---

**Status:** Accepted · 2026-12-11 · revised 2026-12-12

## Context

`focus <direction>` moves through the tiled layout. A floating window sits over the tiles and has no place in that layout, so no key reached it from a tiled window: Calculator over an editor took Command-Tab or a click. Leaving a floating window started at the tiled window under its centre.

A separate command to switch between tiled and floating windows was considered. It needs a new command and key, and the keys that move focus would still not reach every window.

## Decision

- For `focus <direction>` only, every floating window of the focused workspace is put into a copy of the tiled layout, and the move runs in that copy as it does for tiled windows. The layout itself does not change.
- Its place is beside the tiled window under its centre in the direction pressed, whatever the orientation of the container around that window: for left and right, after it when the centre is in the right half of that window, before it otherwise; for up and down, the same with the lower half. For the move the tiled window and its floating windows share a container of that orientation. Where frames overlap, the tiled window on top counts.
- When the centre is over no tiled window, in a gap between tiles, in the gap at the edge of the monitor or off the tiles altogether, the nearest tiled window counts. A centre beyond that window's right (or lower) edge counts as its right (or lower) half.
- In an accordion laid out along the direction it goes to the start or the end of the accordion instead, by the halves of the whole accordion, not of the window shown, whose windows are offset from each other. Every window of an accordion is under the floating window in turn, so beside the window shown it would come between every two windows on the way through.
- On a workspace with no tiled window the floating windows make the layout alone.
- Several floating windows at one place keep the order of their centres.
- In the copy the floating windows are the least recently used in their containers, so entering a container across its orientation reaches the same tiled window as without them.

- With a floating window focused, `layout tiles|accordion|horizontal|vertical` changes the container of the same tiled window. A floating window has no container of its own, and refusing made the keys that change the layout stop working whenever a floating window had focus.

## Consequences

- From the tile under a floating window, one press in the direction the floating window lies reaches it, in any layout; the next press goes on as from the tile. From the floating window, the opposite direction returns to the tile.
- In a vertical container left and right reach a floating window too, and in a horizontal one up and down.
- Between tiles that have no floating window over them, focus moves as before.
- Where a floating window lands depends on where it is: moving it over another tile changes which keys reach it.
- `move`, `swap` and `join-with` still work on tiled windows only.
