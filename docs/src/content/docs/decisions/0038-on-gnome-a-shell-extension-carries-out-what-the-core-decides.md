---
title: "38. On GNOME a shell extension carries out what the core decides"
---

**Status:** Accepted · 2026-12-10

## Context

Ubuntu Desktop runs GNOME on Wayland. On Wayland a program cannot move, resize, hide or focus the windows of other applications: only the shell can. So UDSpace needs code inside the shell, or a shell of its own that replaces the user's session.

A proof of concept tried the first way on Ubuntu 26.04 with GNOME Shell 50, in a session without a screen that had two monitors of different sizes. The code of the proof of concept was thrown away. What it showed:

| Question | Result |
| --- | --- |
| Monitors | The shell gives the frame, the usable area, the scale and the connector name of every monitor. The usable area leaves out the top bar. |
| Windows | The shell gives every window with a number, title, application identifier, process, kind (normal, dialog, popup and others), the window it belongs to, and whether it is minimized, maximized or in full screen. Windows of X11 applications are listed the same way; they have a window class and no application identifier. |
| Placing a window | A window takes the exact frame it is asked for. The frame changes a moment after the call, not during it. A terminal took 637 by 1039 points when asked for 640 by 1048, because it sizes in steps of a character. A window of an X11 application that refuses the size also ignores the new position when both are asked for in one call; a separate call for the position works. |
| Hiding by moving away | Not possible. The shell keeps at least 75 points of a window on a monitor, and with two monitors side by side the far corner of one is the edge of the other. |
| Hiding by minimizing | Works, and without the animation. A frame asked for while a window is minimized is applied when it is shown again. A minimized window stays in the window switcher and in the overview. |
| Key bindings | A key combination is taken and given back while the shell runs. The shell refuses one it uses itself: of ten that were tried, the four that GNOME binds were refused and the other six worked. A combination bound by the settings service and not by the shell is not refused. |
| Disable and enable | Three times in a row with nothing left behind and no warning. The extension is disabled when the screen locks unless it asks to stay; this is how GNOME documents it, and the session of the proof of concept has no lock screen to try it on. |
| A slow or stuck extension | Everything in the extension runs on the one thread that also draws the screen. A call that waits makes the whole desktop stop. |
| Transport | A Unix socket connects in less than a millisecond and carries lines of JSON both ways. D-Bus would work too, but it needs a large library on the Rust side and gives nothing the socket lacks. |

## Decision

- UDSpace on GNOME has two parts: the UDSpace process, with the same core as on macOS, and a GNOME Shell extension. The extension reports what happens and carries out effects. It decides nothing: no layout, no rules, no workspaces.
- They talk over a Unix socket in the runtime directory of the user, in lines of JSON, like the command line does. The UDSpace process listens; the extension connects, and tries again with a growing pause when the process is not there. The first line each way names the version of the protocol, and a version the other side does not know ends the connection with a message the user can read.
- The extension never waits. Every read and write is asynchronous.
- A window of a workspace that is not shown is minimized by the extension, without animation. The extension remembers which windows it minimized itself, so a window the user minimizes is still reported as minimized. When the user picks a hidden window in the window switcher or the overview, the shell reports the focus and the core shows the workspace of that window.
- UDSpace sends the orders of one step of the core together, and the extension carries them out
  in a fixed sequence: frames, shows, the focus asked for, hides. It reports no focus that the
  shell moved because of its own hides, and takes the focus away instead of letting the shell
  give it to a window on another monitor. A window it hid that someone else shows without focus
  is hidden again.
- GNOME's own workspaces are not used. UDSpace keeps every window on the GNOME workspace it is on.
- The extension reports the frame a window really took, when it has stopped changing. It asks for the position and the size in two calls: first both, then the position alone. Checking the placement of windows later showed that a terminal on Wayland given less than its smallest size also ignores the position asked for with the size.
- A key combination the shell refuses is reported to the user with the name of the GNOME shortcut that holds it. The combinations of the settings service are looked up in the settings, because the shell does not refuse them.
- The extension reports the start and the end of a move or a resize the user makes with the
  pointer, as the shell announces them, and the end with the frame the window was left at and
  the place of the pointer. The core decides what the drag means, as on macOS.
- While `focus-follows-mouse` is on, UDSpace asks the extension to read the pointer. The
  extension reports where it came to rest, with the topmost window there, only in the normal
  mode of the shell and with no button held. UDSpace focuses the window the core names only when
  it is that window, so a menu or another window in front keeps the focus where it is.
- The top-bar icon shows what UDSpace sends: the text, the pause symbol and the lines of the
  menu, worked out by the same code as the menu-bar icon of macOS. A line that is chosen sends its
  action back as it was given. Without UDSpace the icon shows the state of the connection.
- When the connection ends, the extension shows every window it had hidden, gives back every key combination and stops reading the pointer.
- Supported: the current and the previous Ubuntu LTS with their default GNOME session on Wayland. Each release of GNOME may change the calls of the shell, so the extension names the versions it was tried on and is checked on each of them.

## Consequences

- The user keeps the GNOME session, the top bar, the overview and the lock screen.
- An application sees that its window is minimized while its workspace is hidden. Some applications pause video or stop drawing then.
- The backend cannot ask the system a question and wait for the answer. It works from what the extension reported, and asks for a full list of monitors and windows when it connects.
- The extension must be looked at again for every release of GNOME.
- Other desktops need a backend of their own. The protocol does not depend on GNOME, so such a backend can reuse the UDSpace side.
- What happens when the screen locks, the shell restarts or the session ends is decided in [decision 42](../0042-on-linux-udspace-is-a-user-service-and-the-extension-stays-through-the-lock-screen/).
