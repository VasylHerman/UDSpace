---
title: "40. A window that needs more room takes it from its neighbour"
---

**Status:** Accepted · 2026-12-11

## Context

Many applications have a smallest size. On GNOME, Text Editor and Files do not get narrower than
360 points, and a terminal not narrower than about 320. Six windows side by side on a monitor
1920 points wide get 320 each, so some of them take more than their place and cover their
neighbours. Until now the core asked such a window into its place twice and then left it where it
was: the windows overlapped until the layout changed.

The opposite happens too: a terminal sizes in steps of a character and takes a few points less
than its place, which leaves a gap of a few points.

## Decision

- When a tiled window answers the frame it was asked for with one that keeps the top-left
  corner and is at least 8 points wider or taller, the core learns that size as the smallest
  size of the window and gives it the room: the neighbour after it along that direction gives
  the difference, or the neighbour before it when the window is the last. This is the same
  change as when the user pulls the edge of the window. A neighbour keeps at least 60 points
  and never less than the smallest size learned for it.
- A larger frame somewhere else is not a smallest size. It is a frame from before the window was
  placed, such as the one it had maximized on another monitor, and it changes nothing.
- A report of a frame the core asked for the window earlier is late: a report can arrive after
  a newer request, and on macOS a frame can be read before a newer order is carried out. It only
  leads to asking for the latest frame again. When the window answers with the same frame after
  being asked again, it is believed.
- A window raises its smallest size at most twice. A window that answers every frame with
  another one is not believed after that, so the layout comes to rest in a few steps whatever
  the windows answer.
- A window that takes less than its place, by any amount, changes nothing. The gap of a terminal
  that sizes in steps stays; it is smaller than one character.
- A floating window, a hidden window and a window the user holds change nothing.
- The sizes stay changed after the window closes, as after the user pulled an edge.

## Consequences

- Windows with a smallest size no longer cover their neighbours when there is room for all of
  them. Checked on GNOME 46 and 50 with six windows on one monitor: the frames UDSpace has are the
  frames the shell shows, with no overlap.
- When the smallest sizes add up to more than the monitor, each neighbour keeps its own
  smallest size, or 60 points, and the window that needs the room still covers part of it.
- On macOS the same happens: the backend reports the frame a window took when it is not the one
  it was given.
