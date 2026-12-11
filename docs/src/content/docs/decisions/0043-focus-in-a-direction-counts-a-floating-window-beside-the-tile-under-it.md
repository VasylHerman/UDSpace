---
title: "43. Focus in a direction counts a floating window beside the tile under it"
---

**Status:** Accepted · 2026-12-11

## Context

`focus <direction>` moves through the tiled layout. A floating window sits over the tiles and has no place in that layout, so no key reached it from a tiled window: Calculator over an editor took Command-Tab or a click. Leaving a floating window started at the tiled window under its centre.

A separate command to switch between tiled and floating windows was considered. It needs a new command and key, and the keys that move focus would still not reach every window.

## Decision

- For `focus <direction>` only, every floating window of the focused workspace is put into a copy of the tiled layout, and the move runs in that copy as it does for tiled windows. The layout itself does not change.
- Its place is next to the tiled window under its centre, in the same container: after it when the centre is in the right (or lower) half of that window, before it otherwise. Where frames overlap, the tiled window on top counts.
- When the centre is over no tiled window, in a gap between tiles, in the gap at the edge of the monitor or off the tiles altogether, the nearest tiled window counts. A centre beyond that window's right (or lower) edge counts as its right (or lower) half.
- In an accordion it goes to the start or the end of the container, by the same halves.
- On a workspace with no tiled window the floating windows make the layout alone.
- Several floating windows at one place keep the order of their centres.
- In the copy the floating windows are the least recently used in their containers, so entering a container across its orientation reaches the same tiled window as without them.

## Consequences

- From the tile under a floating window, one press towards the floating window reaches it, the next goes on to the next tile; from the floating window, directions go on to the tiles beside it, or to the next monitor at the edge.
- Between tiles that have no floating window over them, focus moves as before.
- Where a floating window lands depends on where it is: moving it over another tile changes which keys reach it.
- `move`, `swap` and `join-with` still work on tiled windows only.
