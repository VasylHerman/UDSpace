---
title: "28. A window missing from the list of its application is not always closed"
---

**Status:** Accepted · 2026-12-09

## Context

UDSpace learns that a window closed in two ways: the application announces that it destroyed the window, or the window is no longer on the list of windows the application gives. The second way exists because some applications close a window and keep it for later without destroying it.

Checking the fullscreen of macOS on a real machine showed that the list has another meaning too. A window in fullscreen is on a desktop of its own, and an application lists only the windows of the desktop that is shown. When another desktop comes into view, every window of the first one drops off the lists. UDSpace took them all for closed, and when the user came back they appeared as new windows: on the focused workspace, at the end of the layout, with window rules run again.

There is no public way to ask which desktop a window is on.

## Decision

- A window that drops off the list is closed only when both are true: it stays missing for 0.7 seconds, and no other desktop came into view since the application last listed it.
- macOS announces when another desktop comes into view. The announcement and the changed lists do not arrive in a fixed order; the 0.7 seconds cover the gap.
- A window that went missing around such a change is *elsewhere*. It stays in the layout unchanged until it is listed again or destroyed.
- A window the system minimized or put in fullscreen, and the windows of a hidden application, leave the layout and return to the container, position and share of space they had.

## Consequences

- An application that keeps a closed window is noticed 0.7 seconds later than before. Applications that destroy their windows are noticed at once, as before.
- A window that is closed but kept, at the very moment another desktop comes into view, stays in the layout as a gap until its application destroys it or shows it again.
- Windows on a desktop that was never shown since UDSpace started are not known until that desktop is shown. Windows in the fullscreen of macOS are the exception: see [decision 35](../0035-windows-in-the-fullscreen-of-macos-are-found-by-number/).
- UDSpace does not manage desktops. Its workspaces are meant to be used on one desktop; other desktops and fullscreen do not break the layout, and that is all.
