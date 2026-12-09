---
title: "10. A broken invariant is repaired and logged, never a panic"
---

**Status:** Accepted · 2026-12-09

## Context

If the window manager exits unexpectedly the user is left with windows parked off-screen and no key bindings.

## Decision

The core validates its tree after every event in debug builds and repairs it in release builds (re-attach orphans, drop empty containers), logging what it found. Panics are not used for control flow. The process installs a last-resort handler that brings every parked window back on screen before exiting.

## Consequences

- `unwrap` and `expect` are not used on values that depend on the outside world.
- A bug costs the user a strange layout, not their session.
- Logs carry enough detail to turn a repair into a bug report.
