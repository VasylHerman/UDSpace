---
title: "32. The layout is kept in a file and windows are found by application and title"
---

**Status:** Accepted · 2026-12-09

## Context

Ending UDSpace brings every window back into sight, and a new start used to lay all of them out on one workspace. An update or a restart therefore cost the user the whole arrangement. The identifiers UDSpace gives windows do not survive a restart.

## Decision

- The engine describes its layout as plain data with a version number. It is written as JSON to `layout.json` in the state directory of the user, three seconds after a change and when UDSpace ends. The file is replaced in one step.
- At the first scan after a start the saved windows are paired with the windows that exist. The closest match wins: identifier, application and title; then application and title; then identifier and application; last any window of the same application, in order.
- A saved window also records whether it was in the fullscreen of the system. The title still comes first, and the state counts next: windows with the same title in the same state are paired first, the same identifier first; then windows with the same title in the other state; then windows with the same identifier, the same state first; last any window of the application, the same state first. The state never wins over the title: a window that entered or left the fullscreen while UDSpace was not running keeps its place, and does not lose it to another window of its application that only shares the state. Two windows of one application with the same title are told apart this way: the identifier alone cannot, because it holds the order in which the windows were found, and a window in fullscreen is found by another search than the others. A file written before this reads as "not in fullscreen".
- Paired windows are built into the saved tree and window rules do not run for them. Other windows are new windows.
- Windows that are minimized, in the fullscreen of the system or of a hidden application are saved as tiled windows of their workspace.
- A file that cannot be read as this version is not used, with a line that says why.

## Consequences

- A restart, an update and a start at login keep workspaces, containers, sizes and floating windows.
- Two windows of one application with the same title can change places.
- The layout is rebuilt only from windows that exist at the start; a window an application opens later is not put in its saved place.
- A change of the format needs a new version number; an old file is then dropped, not converted.
