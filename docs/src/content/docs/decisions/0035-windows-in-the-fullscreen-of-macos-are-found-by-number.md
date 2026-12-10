---
title: "35. Windows in the fullscreen of macOS are found by number"
---

**Status:** Accepted · 2026-12-10

## Context

A window in the fullscreen of macOS is on a desktop of its own. An application lists only the windows of the desktop that is shown, so a window that is already in fullscreen when UDSpace starts was never seen: it was missing from `list-windows`, no window rule ran for it, and switching to its workspace showed an empty desktop.

The public part of the Accessibility API has no way to reach a window that is not listed. The Accessibility framework also has a function that makes the handle of an element from the token that identifies it: the process, a fixed tag and a number the application gave the element. It is not in the public headers, but it is part of the same framework, needs no permission besides Accessibility and does not need System Integrity Protection switched off.

Leaving such a desktop when the next workspace is empty has the same problem the other way round: there is no window to focus that would bring the desktop back.

## Decision

- The function is looked up when UDSpace runs, not linked. On a macOS without it, or when it gives no element, nothing is found and UDSpace starts as before.
- When the worker of an application starts, it tries the element numbers 0 to 999 of the application, for at most 250 milliseconds: no question waits past the end of that time, and the search stops at once when the application does not answer. An element that is a window in fullscreen and is not known is reported like any other window, followed by its state.
- Other windows found that way are left alone: they are on another desktop, and [decision 28](../0028-a-window-missing-from-the-list-is-not-always-closed/) still applies to them.
- A known window in fullscreen that is missing from the list is never taken for closed. Its application announces when it is destroyed.
- The manager tells the core the state of every window before the first scan, so a window found in fullscreen is placed by the window rules or the saved layout and set aside without being tiled or parked first. Without a rule or a saved place it goes to the workspace shown on the monitor where macOS shows it.
- The core emits `ShowDesktop` when the window that had focus is in fullscreen on a workspace that no monitor shows and the focused workspace has no window to focus. The macOS backend keeps a window of its own on the desktop that cannot be seen or clicked, one point large, and brings UDSpace to the front with it: macOS follows an application to another desktop only when the application has a window there. The window may never sit on the desktop of a fullscreen window. A focus report that arrives in the next half second, such as one for a window the user clicked, is held back and believed when that time ends.

## Consequences

- Windows in fullscreen are known from the start; `list-windows` marks them with `native-fullscreen`.
- Starting an application's worker costs up to a thousand quick questions to it, once.
- The function may change or go away in a later macOS. Then windows in fullscreen are found only once their desktop is shown, as before.
- A window in fullscreen follows its workspace to another monitor. macOS has no call that moves the desktop of such a window, so the core remembers the monitor each of these windows is shown on and emits `MoveFullscreen` when the workspace is shown on another one. The macOS backend then takes the window out of fullscreen, waits until it has stopped changing, moves it to the new monitor and puts it into fullscreen again. It reports no state in between, so the window is never tiled on the way. The user sees the two animations of macOS, about two seconds together. A window that is on the monitor already is left alone. When the window does not leave fullscreen within four seconds, it stays where it is; when it does not enter fullscreen again on the new monitor, it is tiled there like any window. A line is logged in both cases. After a time in which nothing was carried out, such as a locked screen or a pause, the core asks again for every such window that is shown. A workspace that no monitor shows moves nothing: the window is moved when the workspace comes into view.
- After `ShowDesktop` UDSpace is the application in front. Typing goes nowhere until another window gets focus.
- Bringing the Finder to the front was tried first and did not work: without a Finder window on the desktop, macOS stays on the desktop of the fullscreen window.
