---
title: "25. Key bindings use the hotkey service of macOS"
---

**Status:** Accepted · 2026-12-09

## Context

A binding must work whatever application is in front, and the key press must not reach that application. macOS offers two ways: register each combination with its hotkey service, or watch every key press of the user and pick out the bound ones.

## Decision

- UDSpace registers each binding of the active mode with the hotkey service and replaces the whole set when the mode changes or the config is reloaded.
- The service is part of the Carbon framework. There are no generated bindings for it, so the six functions used are declared by hand in the macOS backend.
- A key name means a physical key. The table from key names to key codes is in the backend, and a test checks that every key name of the core has a code.
- `cmd` is Command, `alt` is Option, `ctrl` is Control.
- Bindings macOS refuses are reported. Every five seconds UDSpace checks whether an application has locked keyboard input and reports when that starts and ends.

## Consequences

- No extra permission is needed, and UDSpace never sees what the user types: only a registered combination reaches it. Typing takes the same path as without UDSpace, so there is no typing delay to measure.
- A combination another application registered first cannot be taken.
- While keyboard input is locked, bindings do not work. This cannot be worked around.
- A binding cannot tell the left modifier key from the right one, and a modifier alone cannot be bound.
- The reports go to standard error until UDSpace has a place on screen for them.
