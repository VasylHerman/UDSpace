---
title: "18. A workspace belongs to the monitor it was last put on"
---

**Status:** Accepted · 2026-12-09

## Context

Each monitor shows one workspace, and monitors come and go: a laptop is undocked, a cable is pulled, displays are rearranged. The user expects workspaces to stay where they put them, to remain reachable when a monitor is gone, and to return when it is back.

## Decision

Three rules hold after every change:

- every connected monitor shows exactly one workspace;
- no workspace is shown on two monitors;
- a workspace pinned to a connected monitor is never shown on another one.

Which monitor may show a workspace is decided in this order:

1. The first connected monitor its pin in `workspace-to-monitor-force-assignment` describes.
2. The monitor the user last put it on, while that monitor is connected.
3. Otherwise any monitor: the one that shows it now, or the one in focus.

A monitor is known by an identifier from the backend that survives unplugging and does not depend on position. A disconnected monitor is remembered together with the workspace it showed.

A monitor that shows nothing picks, in order: what it showed before it was disconnected, a workspace that belongs to it (one with windows first), the first unclaimed persistent workspace, then an empty workspace with the lowest free number. The main monitor picks first.

Commands that would break a pin are refused with a message, not silently ignored.

Monitor names in the config are regular expressions. They are matched with `regex-lite`: it has no dependencies and adds little to the binary, and the patterns in a config are short and run rarely, so its slower matching does not matter.

## Consequences

- Rearranging monitors moves no workspace.
- A workspace shown on a borrowed monitor goes home as soon as its own monitor returns.
- Changing a pin and reloading the config moves the workspace to its new monitor at once.
- The same matcher serves window rules.
