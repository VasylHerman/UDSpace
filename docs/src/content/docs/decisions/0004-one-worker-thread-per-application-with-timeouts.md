---
title: "4. One worker thread per application, with timeouts, plus periodic reconciliation"
---

**Status:** Accepted · 2026-12-09

## Context

Every Accessibility call is a blocking message to the target application. A busy or hung application would freeze the whole window manager if called from the main thread. OS notifications about windows are also known to arrive late or not at all.

## Decision

The macOS backend runs one worker thread per application and sets a short timeout on every call. Notifications are applied as they arrive. In addition the backend rescans all applications on a timer and after key moments (app launch, app quit, pointer release), and the core reconciles its model with the scan result.

## Consequences

- A slow application only delays its own windows.
- A timed-out application keeps its last known state instead of losing its windows from the tree.
- The model converges even when a notification is missed.
- Work queued for a window is replaced, not stacked, when a newer request for the same window arrives.
