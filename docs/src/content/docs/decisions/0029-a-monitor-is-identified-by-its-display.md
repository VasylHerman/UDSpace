---
title: "29. A monitor is identified by its display, not by its name"
---

**Status:** Accepted · 2026-12-09

## Context

The core remembers which workspace each monitor showed, so that a monitor that is unplugged and plugged in again gets its workspaces back. That needs an identifier that survives the reconnection. The name of a monitor does not tell two monitors of the same model apart, and numbering them in the order macOS lists them can swap them.

## Decision

- The identifier of a monitor is the identifier macOS keeps for its display across reconnections. When macOS gives none, the name is used, numbered when it is not unique.
- Whether a monitor is built in is asked from macOS, not read from its name.
- Monitor patterns in the config still match by name, `main`, `secondary` and `built-in`; the identifier is not written in a config.
- UDSpace reads the monitors again on every announcement of a change and tells the core only when the list differs from the one before.

## Consequences

- The identifier shown by `udspace list-monitors --json` is not readable, and the built-in display has the same one on every Mac.
- Mirrored monitors count as one monitor.
