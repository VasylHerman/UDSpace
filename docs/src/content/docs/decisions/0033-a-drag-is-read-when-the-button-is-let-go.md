---
title: "33. A drag is read when the button is let go"
---

**Status:** Accepted · 2026-12-09

## Context

A tiled window that the user dragged or resized with the pointer was put back into its frame, several times while the button was still down. The window jumped under the pointer and the layout could not be changed with the mouse at all.

## Decision

- The backend reports a window as taken when it moves or changes size while the main button is down, and as let go when the button is up, with the place of the pointer. On macOS the state of the button is read; no event tap and no further permission are needed.
- While a window is taken, the engine does not ask it back into its frame. Other windows are laid out as always.
- What the drag means is decided once, when the window is let go, from where it was taken and where it was left:
  - The size changed by eight points or more: the edge that was pulled moves room between the window and its neighbour on that side, in the closest container that divides that direction. Without a neighbour there, nothing changes. The neighbour keeps at least sixty points.
  - Otherwise, the pointer is over another tiled window in sight: the two change places.
  - Otherwise, the pointer is on a monitor that shows another workspace: the window moves there.
  - Otherwise the window goes back.

## Consequences

- Nothing fights the user while the button is held, at any rate of events.
- Neighbours do not follow an edge while it is pulled; they take their new size when the button is up.
- Letting go always ends in a layout the tree describes.
- A window that its application moves while the user holds the button on something else is treated as taken until the button is up; nothing changes for it then.
