---
title: "Design"
---

UDSpace is split into a core that knows nothing about the operating system and a backend per
platform.

```text
        key press, new window, monitor change, command
                          │  events
                          ▼
┌────────────────────────────────────────────────────┐
│ udspace-core                                       │
│   config · window tree · layout · commands         │
│   one owner of all state, no I/O, no threads       │
└────────────────────────────────────────────────────┘
                          │  effects
                          ▼
          set window frame, focus window, hide window
┌────────────────────────────────────────────────────┐
│ platform backend (macOS first)                     │
│   talks to the OS, one worker thread per app       │
└────────────────────────────────────────────────────┘
```

## Backends

- **macOS** runs inside the UDSpace process and drives windows through the Accessibility API.
- **Linux** is split: a GNOME Shell extension reports events and applies effects, and talks to the
  UDSpace process over a local connection. See [Linux](../linux/).

Because one backend lives in another process, events and effects are plain serializable data, and
effects say what should happen (hide this window), never how. Each backend also declares what it
can do, such as classifying windows itself, and the core adapts.

## Rules the code follows

1. **The core is pure.** It takes an event and the current state and returns the new state plus a
   list of effects. It never calls the operating system, so every rule is unit-tested without a
   display.
2. **One owner of state.** All state lives in one value owned by one thread. There are no global
   variables and no shared mutable state, so two events can never interleave half-way.
3. **The model converges.** Operating-system notifications can be late or missing. The backend
   applies them as they arrive and also rescans periodically; the core reconciles what it believes
   with what the rescan found.
4. **A slow application cannot stall the window manager.** Each application is driven from its own
   worker thread with a timeout.
5. **Sizes are proportions.** A window's share of its container is stored as a fraction, so a
   layout survives a monitor change and can be saved and restored.
6. **Application quirks are data.** Rules for recognising dialogs and popups live in a data file
   that can be overridden, not in code.
7. **No crash on a broken invariant.** The core repairs the tree and reports the problem instead of
   exiting.
