---
title: "27. Windows are classified from what their application says, checked against recordings"
---

**Status:** Accepted · 2026-12-09

## Context

Applications show many things as windows: documents, dialogs, panels, lists of suggestions, tooltips. Only some belong in a layout. macOS gives no single answer; each window carries a role, a kind, title bar buttons and whether it can be resized. Applications differ in what they say, so rules written from memory break on real applications.

## Decision

- A window is tiled, floated or left alone. The decision is one pure function over the attributes of the window.
- An ordinary window is tiled when it can be resized and has a title bar button. Dialogs, panels and windows of a fixed size float. A window that states no kind and has no title bar buttons is left alone.
- `udspace dump-windows` prints the attributes of every window of the application in front, with the decision, in the form the tests read.
- Recordings from real applications are kept in the repository with the expected treatment, written by hand. A test classifies every recording. A report of a wrong decision becomes a new recording first and a rule change second.
- An exception for one application is a line in that function with its recording. There is no separate data file until there are enough exceptions to need one.
- Users change the treatment of a window with a window rule that runs `layout floating` or `layout tiling`. There is no separate setting.
- A window that is left alone is asked about itself again every five seconds, because some applications describe a window fully only after showing it.

## Consequences

- A window left alone wrongly stays where its application put it; nothing breaks, and the dump shows why.
- A user cannot make UDSpace manage a window it leaves alone without a new release.
- Reading the attributes costs about a dozen questions to the application, once per window.
- Recordings contain window titles; they are checked for private text before they are committed.
