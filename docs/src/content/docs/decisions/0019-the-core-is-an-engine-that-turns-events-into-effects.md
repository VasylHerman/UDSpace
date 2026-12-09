---
title: "19. The core is an engine that turns events into effects"
---

**Status:** Accepted · 2026-12-09

## Context

The core must run unchanged behind very different backends: one inside the process on macOS, one in another process on Linux. It must also be testable without a display, down to the frames windows end up with.

## Decision

The core exposes one object, the engine, with one entry point: it takes an event and returns a list of effects.

- Events describe what happened: a scan, a window that appeared or closed, a key press, a command, a new config. Effects describe what must be true: a window has this frame, is hidden, has focus.
- Both hold only plain data. Identifiers are strings chosen by the backend. Nothing in them refers to memory of the engine, so they can be sent to another process or written to a file when a backend needs that. No serialization library is added until one does.
- The engine keeps a model of the backend: the frame it last asked for per window, what was last reported, which windows are hidden, which has focus. After every event it compares the state it wants with that model and emits only the difference.
- A tiled window that reports another frame than it was given is put back, at most twice per frame. After that the engine accepts what the window does until the layout changes.
- Commands run on the focused window. Window rules run by focusing the new window first, which the system is about to do anyway.
- A command that changes nothing returns the reason. Reasons that point at the config, such as `split` while containers are flattened, are shown to the user; reaching an edge is not. A command from the command line always gets its reason.
- The engine does no input or output. To reload the config it emits an effect; the host reads the file and sends the result back as an event.

A simulated backend in the core crate obeys effects on fake windows. Scenario tests are written against it.

## Consequences

- Any session can be reproduced from its list of events.
- A backend stays thin: it translates, it does not decide.
- Saving state across restarts is not part of this decision; it will add an effect when it is designed.
