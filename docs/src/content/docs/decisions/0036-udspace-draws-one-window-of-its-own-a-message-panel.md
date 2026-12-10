---
title: "36. UDSpace draws one window of its own: a message panel"
---

**Status:** Accepted · 2026-12-10

## Context

A reload of the config by a key, or by saving the file, left nothing on screen. The user could
not tell whether it happened, and a config with problems was only marked by a `!` in the menu
bar. While UDSpace was paused, the menu bar showed the word `off`, which reads like a fault.

Until now UDSpace drew nothing but its menu-bar item. Any window it draws itself is a window on
the screen like the others, so it must not be arranged, must not take focus and must not catch
the clicks meant for the windows under it.

## Decision

- A panel at the top centre of the monitor that has focus, just below the menu bar, shows one
  line for two seconds and fades in 0.3 seconds. It announces a reload of the config, by a key,
  by the menu or by a saved file, as `Config reloaded` or `Config has problems: <the first
  problem>`, a pause or resume from the menu as `Paused` or `Resumed`, and
  `run-callback on-window-detected` as `Window rules applied: <n> windows changed` or
  `Window rules applied: nothing to change`. A window counts as changed when its rules changed
  the tree or the fullscreen state; the focus they need to run does not count. From the command
  line the same line is printed in the terminal and no panel shows. A new message replaces the
  one that is showing.
- What to announce, its text and where the panel goes are pure functions in `announce`, covered
  by tests. The AppKit part in `panel` only draws.
- The panel is a borderless `NSPanel` that does not activate UDSpace, so it cannot become the key
  window. It ignores mouse events, so clicks go through. It shows on every desktop, also over a
  window in the fullscreen of macOS, and is left out of the window cycle.
- Its level is the one of modal panels: above ordinary windows, and not one of the levels that
  focus-follows-mouse treats as in the way, so the pointer over it still reaches the window under
  it.
- UDSpace leaves its own process out of the applications it manages, so the panel is never seen
  as a window to arrange. It runs on the main thread; the manager only sends it text and the
  usable area of the monitor.
- Its colours are the system colours of a window and of a label, so it follows the light and the
  dark appearance.
- `show-message-panel = false` in the config switches it off. On a reload, the new config decides
  whether its own reload is announced.
- A reload asked from the command line answers on the command line and shows no panel.
- While paused, the menu-bar item shows the pause symbol of the system as a template image, so
  macOS draws it in the colour of the menu bar. An unread message still adds `!`.

## Consequences

- A reload and a pause are confirmed where the user looks, and a broken config is as visible as
  a working one.
- Other messages, such as a key binding that macOS refused, are not announced in the panel; they
  stay in the menu.
- Whether the panel stays out of focus and clicks, and how it looks on each monitor, can be
  checked only on a Mac, not by the tests.
