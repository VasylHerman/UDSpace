---
title: "35. Windows in the fullscreen of macOS are found by number"
---

**Status:** Accepted · 2026-12-10

## Context

A window in the fullscreen of macOS is on a desktop of its own. An application lists only the windows of the desktop that is shown, so a window that is already in fullscreen when UDSpace starts was never seen: it was missing from `list-windows`, no window rule ran for it, and switching to its workspace showed an empty desktop.

The public part of the Accessibility API has no way to reach a window that is not listed. The Accessibility framework also has a function that makes the handle of an element from the token that identifies it: the process, a fixed tag and a number the application gave the element. It is not in the public headers, but it is part of the same framework, needs no permission besides Accessibility and does not need System Integrity Protection switched off.

Leaving such a desktop when the next workspace is empty has the same problem the other way round: there is no window to focus that would bring the desktop back.

## Decision

- When the worker of an application starts, it tries the element numbers 0 to 999 of the application, for at most 250 milliseconds, and stops at once when the application does not answer. An element that is a window in fullscreen and is not listed is reported like any other window, followed by its state.
- Other windows found that way are left alone: they are on another desktop, and [decision 28](../0028-a-window-missing-from-the-list-is-not-always-closed/) still applies to them.
- A known window in fullscreen that is missing from the list is never taken for closed. Its application announces when it is destroyed.
- The manager tells the core the state of every window before the first scan, so a window found in fullscreen is placed by the window rules or the saved layout and set aside without being tiled or parked first.
- The core emits `ShowDesktop` when the window that had focus is in fullscreen on a workspace that no monitor shows and the focused workspace has no window to focus. The macOS backend brings the Finder, which shows the desktop, to the front, and drops the focus reports that come meanwhile so that a Finder window of another workspace is not followed.

## Consequences

- Windows in fullscreen are known from the start; `list-windows` marks them with `native-fullscreen`.
- Starting an application's worker costs up to a thousand quick questions to it, once.
- The function may change or go away in a later macOS. Then windows in fullscreen are found only once their desktop is shown, as before.
- After `ShowDesktop` the Finder is the application in front. Typing goes to it until another window gets focus.
