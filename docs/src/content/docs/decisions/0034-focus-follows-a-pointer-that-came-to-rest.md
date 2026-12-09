---
title: "34. Focus follows a pointer that came to rest"
---

**Status:** Accepted · 2026-12-09

## Context

Some users want the window under the pointer to have focus without a click. Done carelessly it takes focus away while the user works: on the way across other windows, while a menu is open, during a drag, or right after focus was set from the keyboard.

## Decision

- The setting is `[focus-follows-mouse] enabled`, off by default.
- The backend reads the place of the pointer every forty milliseconds while the setting is on. No event tap and no further permission are needed.
- Focus moves only when the pointer moved and was then at the same place twice in a row, no button is down and no window is held.
- The engine names the window: a window in sight that is laid out at that point, floating windows before tiled ones, and never another window while the focused one is under the pointer too.
- The backend then asks the window server what covers the point. A menu that is open, the menu bar or a window of another application in front means that focus stays.
- Layers of the screen that cover everything without showing anything, as the Dock and the notifications have, are not in the way.

## Consequences

- Passing over windows on the way somewhere does not change focus; resting on one does, after about a tenth of a second.
- Focus set from the keyboard stays until the pointer moves.
- While the setting is on, UDSpace wakes up twenty-five times a second.
- A window of an application that UDSpace does not manage, lying over a tiled window, keeps focus from moving to the window below it.
