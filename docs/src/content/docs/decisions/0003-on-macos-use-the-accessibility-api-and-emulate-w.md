---
title: "3. On macOS, use the Accessibility API and emulate workspaces"
---

**Status:** Accepted · 2026-12-09

## Context

macOS has no public API for third-party window managers and none for controlling its own virtual desktops. The alternatives are private system calls that require disabling System Integrity Protection, or the public Accessibility API.

## Decision

UDSpace moves, resizes and focuses windows through the Accessibility API only. Workspaces are UDSpace's own: windows of a workspace that is not shown are parked just outside the visible area of their monitor and brought back when the workspace is shown.

## Consequences

- Users grant one permission (Accessibility) and never touch System Integrity Protection.
- Workspace switching is instant, with no system animation.
- A parked window may leave a sliver of at most one pixel at a screen edge; the parking position must be chosen per monitor arrangement.
- System features that list all windows (for example the window overview) show parked windows too.
