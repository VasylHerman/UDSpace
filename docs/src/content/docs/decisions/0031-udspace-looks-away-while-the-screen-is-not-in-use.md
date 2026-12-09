---
title: "31. UDSpace looks away while the screen is not in use"
---

**Status:** Accepted · 2026-12-09

## Context

When the displays go to sleep, applications stop listing most of their windows. Read as it is, every window was closed, and on wake every window is new: all of them land on the focused workspace and the layout is lost. The same time brings monitors that disappear and come back, and windows that macOS moves on its own.

## Decision

- macOS announces when the displays sleep and wake, when the computer sleeps and wakes, when the screen is locked and unlocked, and when another user takes the session and gives it back. Each is a reason for the screen not being in use.
- From the first reason until two seconds after the last one ended, the window manager looks away: applications are not asked about their windows, what they announce is not acted on, orders wait, and of the changes of the monitors only the last one is kept.
- A window that dropped off the list of its application just before the announcement is treated like a window of a desktop that went out of view: known, not closed.
- Afterwards the last monitors are taken, every application drops the windows that do not exist any more and looks at the rest, and the window manager says again where every window belongs.

## Consequences

- The layout is the same after sleep and lock as before, with any number of monitors.
- A window closed while the screen was not in use leaves the layout two seconds after the screen is in use again, not at once.
- If macOS did not announce the end of such a time, UDSpace would stay looking away until restarted. The announcements come in pairs and no such case is known.
