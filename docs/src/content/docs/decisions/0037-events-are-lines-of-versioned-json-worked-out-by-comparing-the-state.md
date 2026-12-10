---
title: "0037. Events are lines of versioned JSON, worked out by comparing the state"
---

**Status:** Accepted · 2026-12-10

## Context

A status bar shows the active workspace, the focused window and the binding mode. With only the
queries it has to run `udspace list-workspaces` again and again, which is late and wasteful. It
needs to be told when something changes.

The events and effects the core exchanges with a backend describe what happens to windows, not
what a status bar shows, and changing them touches every part of UDSpace. The thread that owns
the window state must never wait for a reader.

## Decision

- `udspace subscribe [focus] [workspace] [mode]` asks the running UDSpace over the socket the
  command line already uses. The answer line says yes or no as for any command; after a yes the
  same connection carries one JSON object per line until it ends.
- Each object has `event`, its kind, and `version`, the version of this format, starting at 1.
  New fields may be added within a version. A field that is removed or changes its meaning
  needs a new version.
- What to send is worked out in the macOS backend, after every message the manager thread
  handles, by comparing the event of each kind as it would be printed now with the one before,
  the way the menu-bar status is. The core's events and effects stay as they are. The
  comparison is pure code in `events`, covered by tests.
- A new subscriber gets the state now of every kind it asked for, then only changes.
- Each subscriber has a queue of at most 256 lines. The manager thread only tries to add to it
  and never waits; a subscriber whose queue is full, or whose reader is gone, is dropped. The
  socket thread of the connection writes the lines with the usual five-second limit, and looks
  once a second whether the reader closed its end, so a gone reader is let go even when nothing
  changes.
- When UDSpace ends on purpose, from the menu or by a signal, every subscriber gets a last line,
  `{"event":"end","version":1}`, before the windows are brought back. Ending waits until each
  of them wrote it or went away, within the time it already gives to bringing the windows back.
- The command line does not print that line and exits with `0`. A stream that ends without it
  was cut, because the subscriber fell behind or UDSpace stopped by a fault: the command says so
  on standard error and exits with `3`, so a script knows to start again.
- While no line comes, the command line looks once a second whether its standard output is still
  open, by asking the system whether the output is hung up, and exits with `0` when it is not.
  So `udspace subscribe | head -n 1` ends at once, not at the next change.

## Consequences

- A status bar is told at once, and nothing it does can slow the window manager or make its
  memory grow.
- The state is read after every message of the manager thread, but only while somebody
  subscribes.
- A change that is undone before the manager thread is done with a message is not seen.
- A reader that is dropped for falling behind sees exit code `3` and has to start again; the
  first lines it then gets are the state now.
- A subscriber that is too far behind when UDSpace ends gets no last line either, and also sees
  `3`.
- Whether the stream follows real switches of workspaces and modes can be checked only on a Mac,
  not by the tests.
