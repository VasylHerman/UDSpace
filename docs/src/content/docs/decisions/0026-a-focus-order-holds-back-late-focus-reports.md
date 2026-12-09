---
title: "26. A focus order holds back late focus reports"
---

**Status:** Accepted · 2026-12-09

## Context

Focus has two sources. The user focuses a window with a click or the application switcher, and macOS reports it. A command focuses a window, and UDSpace orders macOS to follow. macOS carries out an order a moment later, and until then it can still report the window that had focus before. If UDSpace believed that report, it would move its own focus back, and quick presses of a focus key would end on the wrong window.

## Decision

- After a focus order, a report about another window is held back until macOS reports the ordered window, or until half a second has passed.
- A newer order replaces the one being waited for.
- If the ordered window never gets focus, the last report held back is believed, so UDSpace ends where the focus of macOS really is.
- Only the application in front reports focus. Its worker reads the focused window when the application announces a change of focus, of the main window, or that it came to the front.
- To focus a window, the worker of its application brings the application to the front, makes the window the main one and raises it, all through the accessibility interface.

## Consequences

- A click on another window within half a second of a focus command is followed half a second late.
- The gate is a small value with its own tests; it needs no clock of its own and no thread.
- On a workspace without windows the focus of macOS stays where it was.
