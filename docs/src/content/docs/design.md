---
title: "Design"
---

UDSpace is split into a core that knows nothing about the operating system and a backend per
platform.

```text
        key press, new window, monitor change, command
                          │  events
                          ▼
┌────────────────────────────────────────────────────┐
│ udspace-core                                       │
│   config · window tree · layout · commands         │
│   one owner of all state, no I/O, no threads       │
└────────────────────────────────────────────────────┘
                          │  effects
                          ▼
          set window frame, focus window, hide window
┌────────────────────────────────────────────────────┐
│ platform backend (macOS first)                     │
│   talks to the OS, one worker thread per app       │
└────────────────────────────────────────────────────┘
```

## Backends

- **macOS** runs inside the UDSpace process and drives windows through the Accessibility API.
  See [The macOS backend](#the-macos-backend).
- **Linux** is split: a GNOME Shell extension reports events and applies effects, and talks to the
  UDSpace process over a Unix socket in lines of JSON. The extension decides nothing and never
  waits; a window of a hidden workspace is minimized. See [Linux](../linux/) and
  [decision 38](../decisions/0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/).

Because one backend lives in another process, events and effects are plain serializable data, and
effects say what should happen (hide this window), never how. Each backend also declares what it
can do, such as classifying windows itself, and the core adapts.

## The macOS backend

macOS lets one application ask another about its windows, and tells it when something changes.
Both go through the Accessibility API, and a question waits until the other application answers.
An application that is busy or frozen answers late or never.

```
 main thread            receives what macOS announces, passes it on
      │
      ▼
 manager thread         owns the list of applications and windows,
      │   ▲             sends events to the core in order
      ▼   │
 one worker per         the only thread that asks that application
 application            anything; waits at most one second per question
```

- **The main thread never asks an application anything.** It receives the announcements of all
  applications and of macOS itself, and hands them to the manager.
- **Each application has its own worker thread.** Only that thread waits when the application is
  slow. Work for a frozen application does not pile up: asking it to look again while it is still
  looking changes nothing.
- **The manager is the one thread that owns the state.** It starts a worker when an application
  starts, ends it when the application quits, and turns what workers report into events.
- **Two small threads only wait.** One waits for a signal that ends UDSpace or for a fault in
  another thread, and then has the windows brought back. One looks at the config file once a
  second and asks for a reload when it changed. Neither touches the state.
- **Announcements are not trusted to be complete.** Every five seconds each worker compares what
  it knows with the windows its application lists. For five seconds after an application starts,
  its worker looks every 50 ms, because a starting application may not answer yet.
- **A window is known by a number UDSpace gives it.** macOS has no public identifier for a
  window. The identifier is the process identifier and that number, such as `13710.1`.
- **A window its application no longer lists is closed.** Some applications keep a closed window
  and show the same one again later; it then comes back under the identifier it had.

The same threads carry out what the core decides:

- **A frame is set as size, position, size.** The size comes first so the window fits where it
  goes, and once more after the move, because another monitor can allow other sizes. The worker
  then reads the frame back and reports it when the application chose another one.
- **Only the newest order for a window is carried out.** Orders wait per application; a newer
  one replaces an older one that the worker has not got to yet.
- **A window of a workspace that is not shown is parked**: moved past an edge of its monitor,
  with one point left on it. The edge is chosen so that the window does not show on a
  neighbouring monitor. Bringing it back returns it to the frame it had.
- **A parked window that comes back into sight is parked again.** macOS moves the windows of an
  application back onto the screen when a window of it in the fullscreen of the system comes
  to the front. UDSpace looks where its parked windows are when a parked window moves, when the
  application comes to the front or leaves it, and for a few seconds after the desktop changed.
  It asks at most four times a second, in case macOS refuses the spot.
- **Animations are switched off while placing** for applications that an assistive tool
  switched to animated moves.
- **When UDSpace ends, parked windows come back first.** This covers quitting it, the signals
  that end it, and a fault in any of its threads: the thread that failed brings back the
  windows it knows, the others are asked to, and then UDSpace ends. It does not cover a
  forced end such as `kill -9`.
- **Focus goes both ways.** The worker of the application in front reports its focused window
  whenever the application announces a change. To focus a window, its worker brings the
  application to the front, makes the window the main one and raises it.
- **A window the system set aside leaves the layout and returns to its place.** A minimized
  window, a window in the fullscreen of macOS and the windows of a hidden application are not
  tiled. The core remembers the container, position and share of space each had and puts it
  back there; when that container is gone, the window goes to the end of its workspace. The
  saved layout keeps that place too.
- **A window in the fullscreen of macOS stays on its workspace.** It is on a desktop of its own,
  missing from the list of windows of its application while another desktop is shown; that does
  not make it closed. When its workspace is focused and it is the window to focus there, focusing
  it brings its desktop. When the workspace that holds it is no longer shown and the focused
  workspace has no window to focus, the core asks for the desktop, and the backend brings
  UDSpace to the front with a window of its own on the desktop that cannot be seen. macOS keeps
  such a window on the monitor where it entered fullscreen. When its workspace is shown on
  another monitor, the core asks for the window to be moved, and the backend takes it out of
  fullscreen, moves it and puts it back; the layout hears nothing in between. At startup, before the first scan, the state of every window is told
  first, so such a window is placed by the rules or the saved layout and never tiled or parked;
  without either it goes to the workspace shown on the monitor where macOS shows it.
  Windows on such a desktop are found by trying the element numbers of each application; see
  [decision 35](../decisions/0035-windows-in-the-fullscreen-of-macos-are-found-by-number/).
- **The menu-bar icon is drawn from a description.** After every event the manager works out
  what the icon should show: the active workspace, the mode, the workspaces with windows and
  the messages for the user. That description is plain data with its own tests; the main
  thread draws it only when it differs from the one before.
- **Switched off, UDSpace keeps track and touches nothing.** Every window comes back into
  sight and the key bindings are released. Events still reach the window manager, but what it
  answers is not carried out. Switched on again, the window manager is asked to say
  everything again.
- **The login items of macOS follow the `start-at-login` setting.** At start and after every
  reload of the config, UDSpace asks macOS whether it is a login item and registers or
  unregisters itself when that differs from the setting. This works only for the application
  bundle, not for the bare program.
- **While the screen is not in use, UDSpace looks away.** When the displays sleep, the
  computer sleeps, the screen is locked or another user takes the session, applications stop
  listing their windows and macOS may move windows around. From the announcement of such a
  time until two seconds after it ends, no application is asked about its windows, no window
  is moved and changes of the monitors are only remembered. Afterwards UDSpace takes the
  monitors as they are, drops the windows that were closed in the meantime and says again
  where every window belongs.
- **The layout is written down and built again.** The engine can describe its layout as
  plain data: workspaces, the tiling tree with its sizes, floating windows, and which monitor
  shows what. The manager compares that description after every event and has it written to
  a file three seconds after it changed, and when UDSpace ends. At the next start the engine
  is given the description and, at its first scan, pairs the saved windows with the windows
  that exist and builds the tree out of them. A saved window carries its application, title
  and whether it was in the fullscreen of the system. Pairing goes in rounds: the same title
  in the same state, then the same title in the other state, then the same identifier, then
  only the application. Within a title the state counts before the identifier, so it tells
  apart two windows with one title, but it never wins over a title. See [Files](../files/) and
  [decision 32](../decisions/0032-the-layout-is-kept-in-a-file-and-windows-are-found-by-application-and-title/).
- **A window the user holds is left alone.** When a window moves or changes size while the
  button of the mouse is down, the backend tells the engine that the window was taken, and
  looks at the button thirty times a second until it is up. In between the engine does not
  ask the window back into its frame. When the button is up, the engine compares where the
  window was taken with where it was left and changes the tree: an edge that was pulled
  moves room between the window and its neighbour, a drop on another tiled window swaps the
  two, a drop on another monitor moves the window to the workspace there.
- **Focus follows mouse asks the engine, then the screen.** With the setting on, the manager
  reads the place of the pointer every forty milliseconds. When the pointer moved and then
  rested, with no button down, the engine says which window in sight is laid out there. The
  manager then asks the window server what covers that point, and only when an ordinary
  window of the same application is what the user sees there, and no menu, does the engine
  get the news and move focus.
- **Monitors are read again whenever macOS announces a change** of the monitors, their
  arrangement or their resolution. A monitor is identified by the identifier of its display,
  which stays the same when it is unplugged and plugged in again. After a change, windows
  that are parked are parked again, because the old spot may show on a monitor now, and a
  window that would return to a monitor that is gone returns to the first monitor.
- **A window on another desktop is not closed.** An application lists only the windows of the
  desktop that is shown. A window that drops off the list is closed only when it stays missing
  for 0.7 seconds and no other desktop came into view since it was last listed. See
  [decision 28](../decisions/0028-a-window-missing-from-the-list-is-not-always-closed/).
- **A focus order is not undone by a late report.** macOS may still report the window that had
  focus before. After an order, reports about other windows are held back until macOS reports
  the ordered window, or for half a second. If the ordered window never gets focus, the last
  report held back is believed. See
  [decision 26](../decisions/0026-a-focus-order-holds-back-late-focus-reports/).

## Events and effects

The core is one object, the engine. A backend sends it an event; it answers with a list of
effects. Nothing else crosses the boundary.

| Events (what happened) | Effects (what must be true) |
| --- | --- |
| Scan of all monitors and windows | Set the frame of a window |
| Window appeared, gone, moved, resized, focused | Focus a window |
| Application launched, quit, hidden, shown | Hide or show a window |
| Monitors changed | Close a window |
| Hotkey pressed | Move the pointer |
| Command received | Register exactly these hotkeys |
| Config changed | Show a message, reload the config |

- The first scan starts the window manager. Later scans correct anything single events missed.
- The engine remembers what it asked for and what the backend reported, and emits only the
  difference. An event that changes nothing produces no effects.
- A tiled window that leaves its frame is put back. A window that keeps refusing its frame is
  asked twice and then left alone, so a stubborn application cannot cause a loop.
- Identifiers of windows, applications and monitors are strings chosen by the backend.
  Coordinates are logical points with the origin at the top-left corner of the main monitor.
- A backend says at start what it can do. One that cannot report closed windows is scanned
  from time to time.

## The window tree

Everything UDSpace arranges is in one tree.

```text
workspace 1
  tiles horizontal            the tiling root: always a container
    window a
    accordion vertical        a nested container
      window b
      window c
  floating: d                 windows that are not tiled
```

- **Workspace.** Has one tiling root and four sets of windows that are not tiled: floating, in the
  system's own fullscreen, minimized, and belonging to a hidden application.
- **Container.** Has a layout (`tiles` or `accordion`), an orientation, its children in layout
  order, and the same children in most-recently-used order.
- **Window.** A leaf. The core knows it only by the identifier the backend gave it.
- **Weight.** Each child has a weight; its share of the container is its weight divided by the sum
  of its siblings' weights.

Nodes live in one arena and refer to each other by handles. A handle of a removed node is never
valid again, so a stale reference is detected, not followed.

After every change the tree is **normalized**: empty containers are removed, a container with one
child is replaced by that child, and a nested container gets the opposite orientation of its
parent. The last two follow the `enable-normalization-*` settings. Normalizing twice gives the same
tree as normalizing once.

The tree can also **check and repair itself**. If a bug ever leaves it damaged (a child listed
twice, a window nothing lists, a loop), the repair keeps every window it can still find, puts
orphans back into their workspace, and reports what it found.

## Focus

Focus is a workspace and, unless that workspace has no window that can take it, a window. It is
stored as identifiers and looked up in the tree every time it is read, so it can never point at a
window that is gone.

- The core remembers the order in which windows had focus. When the focused window closes, the
  window focused before it on the same workspace takes over; an empty workspace is focused itself.
- A workspace returns to the window it last had focused when you switch back to it.
- Minimized windows and windows of a hidden application cannot take focus.
- The previously active workspace is remembered for `workspace-back-and-forth`.

## Rules the code follows

1. **The core is pure.** It takes an event and the current state and returns the new state plus a
   list of effects. It never calls the operating system, so every rule is unit-tested without a
   display.
2. **One owner of state.** All state lives in one value owned by one thread. There are no global
   variables and no shared mutable state, so two events can never interleave half-way.
3. **The model converges.** Operating-system notifications can be late or missing. The backend
   applies them as they arrive and also rescans periodically; the core reconciles what it believes
   with what the rescan found.
4. **A slow application cannot stall the window manager.** Each application is driven from its own
   worker thread with a timeout.
5. **Sizes are proportions.** A window's share of its container is stored as a fraction, so a
   layout survives a monitor change and can be saved and restored.
6. **Application quirks are data.** Rules for recognising dialogs and popups live in a data file
   that can be overridden, not in code.
7. **No crash on a broken invariant.** The core repairs the tree and reports the problem instead of
   exiting.
