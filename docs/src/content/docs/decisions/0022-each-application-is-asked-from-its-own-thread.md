---
title: "22. Each application is asked from its own thread"
---

**Status:** Accepted · 2026-12-09

## Context

On macOS, UDSpace learns about windows by asking their applications through the Accessibility API. A question blocks until the application answers. A busy application answers late, a frozen one never, and one slow application must not hold up the windows of all the others. macOS also has no public identifier for a window, and applications do not announce every change.

## Decision

- **One worker thread per application.** It is the only thread that asks that application anything, and it waits at most one second per question.
- **The main thread asks nothing.** It receives announcements and passes them on.
- **One manager thread owns the list of applications and windows.** Workers report to it; it sends events to the core in the order they arrive.
- **UDSpace numbers windows itself.** A window is recognised by comparing handles, which is public API. Its identifier is the process identifier plus a number that is never reused.
- **The list of an application decides whether a window is open.** A window that still exists but is no longer listed counts as closed, and keeps its identifier for when it is listed again.
- **Everything is checked again every five seconds**, and every 50 ms for five seconds after an application starts or a window could not be read.
- Only applications that macOS shows in the Dock are watched.

## Consequences

- A frozen application costs one waiting thread and nothing else. Measured on the test machine: with one application stopped, windows of other applications were reported 13 to 69 ms after the click that closed them.
- A new window is reported within a few milliseconds of the moment its application can answer. An application that is still starting cannot be asked earlier.
- Each running application costs one mostly idle thread.
- A window on a desktop that is not shown is not listed by its application, so UDSpace treats it as closed until that desktop is shown. UDSpace has its own workspaces and expects one desktop.
- Identifiers do not survive a restart of UDSpace. Keeping the layout across restarts will need another way to recognise a window.
- No private API is used, so a macOS update is less likely to break discovery.
