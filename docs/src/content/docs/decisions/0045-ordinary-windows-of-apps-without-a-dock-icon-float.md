---
title: "45. Ordinary windows of apps without a Dock icon float"
---

**Status:** Accepted · 2026-12-12

## Context

UDSpace managed the windows of apps shown in the Dock only. An app without a Dock icon, such as a menu-bar app or a reminder, can still open an ordinary window. That window was not tiled, not floating, not reached by `focus`, not hidden with its workspace and not listed by `udspace list-windows`: it stayed over everything as if UDSpace were not running. Most windows of such apps are popovers and panels from the menu bar, which must stay untouched.

Managing them only through a window rule that names the app was considered. It leaves every such window unmanaged until the user finds out why and writes a rule.

## Decision

- Apps without a Dock icon (accessory apps on macOS) are watched like the others. Background apps that cannot show windows are not.
- Of their windows, only ordinary windows (`AXStandardWindow`) with title bar buttons are managed, and they float. Their panels, popovers, dialogs and windows without buttons are left alone.
- Window rules apply to them as to any other window, so a rule can tile one.

## Consequences

- Such a window takes part in `focus` and `layout` like any floating window and moves with its workspace.
- UDSpace watches more apps: one worker per app, and a slow app does not delay the start, which has a time limit.
- An app without a Dock icon whose popover says it is an ordinary window with title bar buttons would float; none was found among the apps tried.
