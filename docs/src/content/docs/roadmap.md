---
title: "Status and roadmap"
---

UDSpace has reached version 1 on macOS. This page is the source of truth for what works.

| Legend | |
| --- | --- |
| ✅ | Works |
| 🚧 | In progress |
| ⬜ | Planned |

## v1 (macOS)

| Area | State |
| --- | --- |
| Project scaffold, tasks, docs site | ✅ |
| Start page: install commands and a demo to try UDSpace in the browser | ✅ |
| Iteration pipeline: merge, tag, GitHub release, docs, Homebrew | ✅ |
| Config file location | ✅ |
| Config parsing with error messages, `udspace --check-config` | ✅ |
| Key names and commands checked in the config; `udspace <command> --help` | ✅ |
| Window tree, normalization and self-repair | ✅ |
| Tiles and accordion layout, gaps: the computation | ✅ |
| Focus model and most-recently-used order | ✅ |
| Workspaces on monitors, pinning, unplug and replug: the logic | ✅ |
| `focus`, `move`, `swap`, `join-with`, `split`: the logic | ✅ |
| `resize`, `balance-sizes`, `layout`, `fullscreen`, `flatten-workspace-tree`: the logic | ✅ |
| Window rules: matching, once per window | ✅ |
| Engine: events in, effects out; simulated backend for scenario tests | ✅ |
| Binding modes and callbacks: the logic | ✅ |
| The core is linted and tested on Linux in every `ci` run | ✅ |
| Commands (see [Commands](../commands/)) | ✅ |
| Joining commands with `&&`, `\|\|` and `;`; every command says when it fails | ✅ |
| macOS backend: knows every application and window, and each change | ✅ |
| macOS backend: tiles windows, parks the ones of workspaces not shown | ✅ |
| macOS backend: focus | ✅ |
| macOS backend: close a window, move the pointer, reload the config | ✅ |
| macOS backend: minimized windows, the fullscreen of macOS, hidden applications, other desktops | ✅ |
| Windows in the fullscreen of macOS stay on their workspace, also after a restart | ✅ |
| Windows in the fullscreen of macOS follow their workspace to another monitor | ✅ |
| `workspace <name>` on the focused workspace switches between its fullscreen and other windows | ✅ |
| Workspaces: hide and show windows | ✅ |
| Multiple monitors, pinning, per-monitor gaps; plugging, unplugging and rearranging | ✅ |
| Hotkeys and binding modes | ✅ |
| Window rules | ✅ |
| Floating windows; dialogs float and popups are left alone | ✅ |
| `focus` in a direction reaches floating windows: each counts as a neighbour of the tiled window under it | ✅ |
| A floating window is reached in the direction it lies from the tile under it, and `layout` from it changes that tile's container | ✅ |
| Ordinary windows of apps without a Dock icon float; their panels and popovers are left alone | ✅ |
| Dragging and resizing tiled windows with the pointer | ✅ |
| Focus follows mouse | ✅ |
| Menu-bar icon: workspace and mode, messages, pause and resume with a pause symbol, quit | ✅ |
| Message panel: confirms a reload of the config, a pause and a resume | ✅ |
| Message panel: confirms that the window rules were run again, with the number of windows changed | ✅ |
| Menu-bar menu: applications on each workspace, grouping by monitor, a submenu of windows, key hints, status line | ✅ |
| Report a problem from the menu: a new issue filled in with the version, monitors, messages and windows, without window titles | ✅ |
| Release notes of the running version from the version line of the menu | ✅ |
| Windows come back into sight on quit, on a termination signal, when switched off and after a fault | ✅ |
| Layout kept across display sleep, computer sleep and screen lock | ✅ |
| Layout kept across restart | ✅ |
| Reload config on file change | ✅ |
| Start at login | ✅ |
| Command-line client: every command, and queries with JSON output | ✅ |
| `udspace subscribe`: a stream of focus, workspace and mode events for status bars | ✅ |
| `udspace preset`: the fast preset for macOS applied and undone with one command | ✅ |
| Homebrew cask for the command-line binary | ✅ |
| Homebrew install of the signed app; Accessibility permission flow | ✅ |
| User guide: getting started, an example of every setting, command and rule condition, troubleshooting | ✅ |

## Linux (Ubuntu Desktop)

Milestone M5, in progress. [Linux](../linux/) is the guide from install to a config of your own,
with the supported versions.

| Area | State |
| --- | --- |
| Core test suite runs on Linux | ✅ |
| Proof of concept and decision on the approach | ✅ |
| Backend that serves the shell extension | ✅ |
| Shell extension: install, connect, enable and disable cleanly | ✅ |
| Shell extension: report windows, applications and monitors | ✅ |
| Shell extension: apply frames, focus, close and pointer moves | ✅ |
| Workspaces per monitor on GNOME | ✅ |
| Key bindings and conflicts with GNOME shortcuts | ✅ |
| Pointer drag, resize, focus follows mouse | ✅ |
| Top-bar indicator: workspace and mode, messages, menu of workspaces and windows, pause, resume and quit | ✅ |
| User service and start at login; windows shown and the layout kept when UDSpace stops | ✅ |
| Lock screen: tried in a real session | ⬜ |
| Per-platform config sections | ✅ |
| `.deb` package with the binary and the shell extension | ✅ |
| End-to-end run from the `.deb` on both supported Ubuntu releases: `mise run test:e2e` | ✅ |
| User guide for Linux and the table of supported versions | ✅ |
| Tried on a clean Ubuntu Desktop by following the guide | ⬜ |

## Windows 11

Planned after Linux, as a third backend that reuses the core. Nothing is built yet; the plan is in
[issue 108](https://github.com/VasylHerman/UDSpace/issues/108).

| Area | State |
| --- | --- |
| Proof of concept on a Windows 11 machine | ⬜ |
| Backend: knows every window and each change | ⬜ |
| Backend: moves, resizes, hides and focuses windows | ⬜ |
| Which windows are tiled; invisible window borders | ⬜ |
| Key bindings, with the Windows key | ⬜ |
| Monitors with different scaling | ⬜ |
| Icon in the notification area | ⬜ |
| Windows of programs that run as administrator | ⬜ |
| Installer and code signing | ⬜ |

## After v1

- Signed and notarized macOS builds.
