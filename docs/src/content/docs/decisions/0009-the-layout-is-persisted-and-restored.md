---
title: "9. The layout is persisted and restored"
---

**Status:** Accepted · 2026-12-09

## Context

Restarting the window manager, or the OS reporting all windows gone while the screen is locked, must not scramble a layout the user built by hand.

## Decision

The core can serialize its tree (workspaces, containers, fractions, window identities) to a state file and restore from it. The backend saves on every structural change (debounced) and restores on start and after unlock, matching saved windows to live ones by window identifier, then by application and title.

## Consequences

- Restart and screen lock keep the layout.
- The state file has a version; an unreadable or older file is ignored, never fatal.
- Windows that cannot be matched are placed as new windows.
