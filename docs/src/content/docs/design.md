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

## The Linux backend

On GNOME only the shell can move the windows of other applications. A shell extension reports
what happens and carries out effects; the crate `udspace-linux` is the side of the UDSpace process
that serves it. See [decision 38](../decisions/0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/).

```
 GNOME Shell extension            reports, carries out, decides nothing, never waits
      │   ▲
      ▼   │  $XDG_RUNTIME_DIR/udspace/shell.sock, lines of JSON
 reader and writer threads        one of each per connection
      │   ▲
      ▼   │  one channel, together with the command line and the config watcher
 owner thread                     the session and the engine: all the state
```

- **The process listens, the extension connects.** The socket is in a directory of its own in
  the runtime directory of the user, made for that user alone (mode 0700, the socket 0600).
  The extension tries again with a growing pause while UDSpace is not running.
- **One extension at a time.** A connection that says hello while another is connected
  replaces it, and the old one is ended: when the extension is disabled and enabled again
  quickly, its new hello can arrive before UDSpace has seen the old connection end. A
  connection that sends no first line within 5 seconds is ended, so silent connections do not
  pile up.
- **The owner thread never waits for the extension.** A writer thread per connection sends the
  lines; an extension that does not take a line in 5 seconds is stuck, and its connection is
  ended. A line longer than 4 MiB ends the connection too.
- **The backend never asks a question and waits.** It works from what the extension reported,
  and asks for a snapshot of every monitor and window when the extension connects.
- **Either side may end at any time.** When the connection ends, the extension shows every
  window it hid and gives back every key combination; UDSpace keeps its state. When it connects
  again, the snapshot is a scan for the core, which drops the windows that closed meanwhile and
  places the ones that opened, and then everything the core wants is said again: frames, hidden
  windows, focus and keys. A UDSpace that starts again starts from the snapshot.
- **Which windows are managed** is decided by the process from the kind the shell reports: an
  ordinary window tiles, unless it belongs to another window; dialogs, utility windows, toolbars
  and splash screens float; menus, tooltips, notifications, docks, the desktop and kinds this
  build does not know are left alone. A window of an X11 application without an application
  identifier is identified by its window class.

### Protocol

Every line is one JSON object with one key that names the message. The first line each way is a
hello; every other message has an object of fields, `{}` when it has none. Window numbers are
strings. A frame is `{"x":0,"y":32,"width":960,"height":1048}` in logical pixels, with the origin
at the top-left corner of the desktop. A message that UDSpace cannot read is logged and left out,
and the connection stays.

The connection starts like this:

```text
extension → {"hello":{"protocol":4,"shell":"50.1","extension":"1"}}
UDSpace   → {"hello":{"protocol":4,"udspace":"1.0.1"}}
UDSpace   → {"send_snapshot":{}}
extension → {"snapshot":{"monitors":[...],"windows":[...],"focused":"101"}}
```

When UDSpace does not know the protocol number, or the first line is not a hello, it answers
`{"refuse":{"reason":"..."}}` and closes the connection; `reason` is a sentence the extension
shows to the user. Reports that arrive before the snapshot are not used, and UDSpace sends no
effects before it. The extension sends its snapshot only when `send_snapshot` asks for it, also
when it connects again, and UDSpace may ask again at any time.

From the extension:

| Message | Fields | Meaning |
| --- | --- | --- |
| `hello` | `protocol`, `shell`, `extension` | The first line: the protocol number and the versions of GNOME Shell and the extension. |
| `snapshot` | `monitors`, `windows`, `focused` | Everything the shell shows; the answer to `send_snapshot`. `focused` is a window number or `null`. |
| `window_opened` | `window` | A window opened. |
| `window_changed` | `window` | The title, application, kind or parent of a window changed. The frame and the state in it are the ones reported last; UDSpace keeps the frame it knows. A window that became a dialog or got a parent floats, one that became ordinary without a parent is tiled, unless `layout floating` or `layout tiling` placed it, typed by the user or run by a window rule. |
| `window_closed` | `window` | The window with this number closed. |
| `window_frame` | `window`, `frame` | The frame a window really took, once it stopped changing. |
| `window_state` | `window`, `state` | The user or the system changed the state of a window. |
| `window_focused` | `window` | A window got keyboard focus. |
| `monitors_changed` | `monitors` | Monitors were connected, disconnected or rearranged: all of them now. |
| `key_pressed` | `keys` | A combination of `bind_keys` was pressed, written the same way. |
| `window_grabbed` | `window` | The user took a window with the pointer, to move it or to pull one of its edges. UDSpace leaves it where the user puts it until it is let go. |
| `window_released` | `window`, `frame`, `x`, `y` | The user let go of the window: the frame it was left at and where the pointer was. |
| `pointer_rested` | `x`, `y`, `window` | The pointer moved and came to rest, with no button held and the shell in its normal mode. `window` is the topmost window shown there, of any kind, and is left out when there is none. Sent only while `follow_pointer` asks for it. |
| `menu_opened` | | The user opened the menu of the top-bar icon: the messages in it are read. |
| `menu_chosen` | `action` | The user chose a line of the menu of the top-bar icon; `action` is the action of the line as `status` gave it. |

A monitor is `{"id","name","frame","usable","scale","primary","built_in"}`: `id` is the name of
the connector, such as `DP-1`, `usable` is the frame without the top bar, and `scale` is how many
pixels of the monitor make one logical pixel. Mirrored monitors are one monitor, named after the
first of them. GNOME 47 and later give the connectors to the extension directly; on GNOME 46 the
extension asks `org.gnome.Mutter.DisplayConfig` over D-Bus, without waiting, and sends the
snapshot once the answer is there.

A window is `{"id","app_id","wm_class","app_name","title","kind","transient_for","frame","state"}`:
`id` is the window number of the shell, which stays the same while the window exists. `app_id` is
the `.desktop` identifier the window tracker of the shell found for the window, without `.desktop`;
a window of a native application with no `.desktop` file gives its own application identifier,
and a window of an X11 application with none has no `app_id`. `wm_class` is the window class of a
window of an X11 application, which UDSpace uses when there is no `app_id`. `kind` is the window
type of the shell in lower case with underscores (`normal`, `dialog`, `modal_dialog`, `utility`,
`dropdown_menu`, `popup_menu` and the others), `transient_for` is the number of the window it
belongs to, and `app_id`, `wm_class` and `transient_for` may be left out. `state` is `normal`,
`minimized`, `maximized` or `fullscreen`, in that order of weight: a minimized window in full
screen is `minimized`. A window the extension minimized to hide its workspace is `normal`. A
maximized window stays in the layout, so UDSpace treats it as `normal`.

The extension reports a window once the shell has set it up, on the next turn of its main loop
after the window was created, so that its application and kind are known. It reports a frame
when the frame has not changed for 100 milliseconds: a window takes its frame a moment after it
was asked for, and a drag changes it many times a second. It reports nothing that did not change
since its last report, and on `send_snapshot` it starts again from the snapshot. The shell has no signal
for a window that gets or loses its parent after it was shown, so the extension looks at the
parents of the windows once a second and reports the ones that changed.

The shell announces the start and the end of a move or a resize of a window (`grab-op-begin`
and `grab-op-end`). The extension reports one the user makes with the pointer; one started from
the keyboard menu of the window is not, because the pointer says nothing about where that window
was left. The end is reported once the frame has not changed for 100 milliseconds, with the place
of the pointer when the button went up, because an application takes its last size a moment
after. What the drag means is decided by the core, as on macOS: see
[decision 33](../decisions/0033-a-drag-is-read-when-the-button-is-let-go/). When the extension
connects again while a window is held, its end is never reported, and UDSpace lets go of the
window at the snapshot, with the pointer nowhere.

To the extension:

| Message | Fields | Meaning |
| --- | --- | --- |
| `hello` | `protocol`, `udspace` | The answer to a hello whose protocol UDSpace knows. |
| `refuse` | `reason` | The answer to a hello UDSpace cannot accept; the connection ends after it. |
| `send_snapshot` | | Send a `snapshot`. |
| `orders` | `orders` | The orders of one step of the core, a list of the messages below from `set_frame` to `move_fullscreen`, each written as on a line of its own. UDSpace sends every order this way. |
| `set_frame` | `window`, `frame` | Put a window at this frame. The position is asked for again in a call of its own. |
| `focus` | `window` | Give a window keyboard focus and raise it. |
| `hide` | `window` | Minimize a window, without animation: its workspace is not shown. |
| `show` | `window` | Show a window that `hide` minimized. |
| `close` | `window` | Ask a window to close, as its close button does. |
| `move_pointer` | `x`, `y`, `unless_within` | Move the pointer, unless it is inside the frame `unless_within` when that is given. |
| `bind_keys` | `keys` | Take exactly these key combinations and give back every other. A combination is modifiers and a key joined by dashes, such as `alt-shift-h`; `cmd` is the Super key. |
| `move_fullscreen` | `window`, `to` | Have a window in full screen on the monitor whose usable frame is `to`. |
| `follow_pointer` | `enabled` | Report where the pointer comes to rest, or stop: the setting `focus-follows-mouse`. Sent after the snapshot and whenever the setting changes. |
| `message` | `text` | Tell the user something. |
| `status` | `text`, `paused`, `menu` | What the top-bar icon shows, sent after the snapshot and whenever it changes. |
| `open_file` | `path` | Open a file in the application the desktop opens it with: the config file chosen in the menu. |
| `open_url` | `url` | Open a web address in the browser: the documentation chosen in the menu. |

How the extension carries out the orders that place windows:

- **One step at a time.** The orders of an `orders` message are carried out together: the frames
  first, then the windows shown again, so that a window takes its frame while it is still hidden
  and is never seen moving into place; then the focus UDSpace asked for; the hides last. When the
  window with focus is about to be hidden and UDSpace asked to focus no window, as when the
  workspace shown now is empty, the extension takes the input focus away from every window
  first: minimizing the window with focus would make the shell give it to the topmost window of
  its workspace, on any monitor. Focus reports are held back while the orders are carried out;
  afterwards the focus is reported only when it is not the window UDSpace asked for and not
  the result of a hide. Protocol 1 sent each order on a line of its own.
- **A hidden window shown by someone else** is waited for, for 0.25 s. The window switcher and
  the overview show a window and focus it: the focus is reported, also when UDSpace knew that
  window as focused, and UDSpace shows its workspace. An application that shows its own window
  does not focus it, and the extension hides it again.

- **`set_frame`** first leaves the maximized state, which includes a window tiled to half the
  screen: the shell keeps a maximized window at the size of the monitor. GNOME 46 names the
  calls for that state differently from GNOME 50; the extension looks for the old call rather
  than guess from the version. Then it asks for the frame. A window that refuses the size also
  ignores the position asked for in the same call, a window of an X11 application as well as a
  terminal on Wayland given less than its smallest size, so every window gets a second call for
  the position alone.
- **The frame a window really took** comes a moment after the call. The reporter takes the frame
  asked for as the frame UDSpace knows, and sends `window_frame` once the window has not changed
  for 0.1 s when the frame is another one, such as a terminal that sizes in steps of a
  character. A window that does not change at all within 0.5 s refused the frame, and its frame
  is sent then. A minimized window takes its frame only when it is shown, and is reported then.
- **A window larger than its place** that kept the top-left corner it was given has a smallest
  size: the core remembers it and takes the room from its neighbour, as when the user pulls an
  edge, down to the neighbour's own smallest size. A report of a frame asked for earlier is late
  and only leads to asking again. Any other frame that is not the one asked for is asked for
  again at most twice, then kept. See
  [decision 40](../decisions/0040-a-window-that-needs-more-room-takes-it-from-its-neighbour/).
- **`focus`** activates the window with the current time of the shell, which works without an
  action of the user, and raises it. **`close`** asks the window to close; an application may
  ask the user first. A message for a window that is gone is left out.
- **`move_pointer`** reads where the pointer is and leaves it there when it is inside
  `unless_within`.
- **`bind_keys`** comes after the snapshot and at every change of mode and reload of the config.
  The extension gives back the combinations not in the list and takes the new ones from the
  shell as accelerators, such as `<Alt><Shift>h`, allowed in the normal mode of the shell only.
  A key name is the key symbol of the QWERTY layout, such as `grave` for `backtick`, which the
  shell finds on any level of the keyboard layout. A combination the shell refuses, and one a
  shortcut of the settings service holds, is told to the user with the name of the GNOME
  shortcut, with an offer to turn it off while UDSpace binds it; see
  [decision 41](../decisions/0041-gnome-shortcuts-in-the-way-are-turned-off-only-while-udspace-binds-them/).
  When the connection ends the extension gives back every combination and every shortcut it
  turned off.
- **`follow_pointer`** with `enabled` true starts a timer that reads the place of the pointer
  every forty milliseconds; when the pointer moved and was then at the same place twice in a row,
  with no button held and no menu of the top bar, overview or dialog of the shell in front, the
  extension sends `pointer_rested` with the topmost window shown there. UDSpace asks the core
  which window is laid out there and focuses it only when that is the window in front: a menu or
  another window in front keeps the focus where it is. The timer stops when the connection ends.
  See [decision 34](../decisions/0034-focus-follows-a-pointer-that-came-to-rest/).
- An order that is not as the protocol says is logged by the extension and left out.

The top-bar icon is drawn by the extension from `status`, which UDSpace works out from the core
with the same code as the menu-bar icon of macOS (`udspace_core::menu`), so both show the same
state and offer the same actions:

- **`status`** has the text next to the icon, such as `*1 | 2 · resize !`, whether the pause
  symbol shows before it, and the lines of the menu. A line is `{"separator":{}}`,
  `{"text":{"text"}}`, `{"item":{"title","action","checked"}}` or
  `{"submenu":{"title","action","checked","entries"}}`. An `action` is one of
  `{"workspace":{"name"}}`, `{"focus_window":{"window"}}`, `{"set_enabled":{"enabled"}}`,
  `{"reload_config":{}}`, `{"open_config":{}}`, `{"open_docs":{}}` and `{"quit":{}}`. The
  extension does not read it: a line that is chosen sends it back in `menu_chosen`. UDSpace sends
  `status` in the same step as the orders that changed it, after them, and only when it differs
  from the last one sent on the connection, so the icon follows a switch of workspace at once.
- **A status that comes while the menu is open** changes the text at once; the menu is built
  again when it closes, so that it does not change under the pointer. The shell opens a submenu
  inside the menu, and its line cannot be chosen itself: the first line of the submenu, **Show
  workspace**, does what it would do.
- **Without UDSpace** the icon shows `UD`, dimmed, and the menu says whether the extension waits
  for UDSpace, connects, or was refused and why.
- **`menu_opened`** marks the messages of the menu as read, which takes the `!` off the text.
  The messages are a config that could not be loaded or reloaded, until a config loads.
- **Pause** sends the extension a `message`, an empty `bind_keys`, `follow_pointer` off and a
  `show` for every window UDSpace manages; the extension shows only the ones it hid. While paused
  UDSpace keeps track of the windows and sends no orders and no key combinations. **Resume** says
  everything again, as after a snapshot. **Quit** ends UDSpace; the extension shows every window
  it hid, as whenever the connection ends.
- **`open_file`** and **`open_url`** are opened without waiting, with the application the desktop
  opens the file or the address with. The extension opens only an absolute path and an address of
  the web. When there is no config file yet, UDSpace first writes one with the built-in config.

The types of every message are in `crates/udspace-linux/src/protocol.rs`, which the tests use to
stand in for the extension. A session recorded from the extension on GNOME Shell 46,
`crates/udspace-linux/tests/sessions/two-monitors.jsonl`, with a native and an X11 test
application that open dialogs, menus and utility windows, is replayed against the backend, and
the tests end the extension and UDSpace in turn and check that the windows the shell shows are
the ones the core says are visible, where the core put them.

## Events and effects

The core is one object, the engine. A backend sends it an event; it answers with a list of
effects. Nothing else crosses the boundary.

| Events (what happened) | Effects (what must be true) |
| --- | --- |
| Scan of all monitors and windows | Set the frame of a window |
| Window appeared, changed, gone, moved, resized, focused | Focus a window |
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
