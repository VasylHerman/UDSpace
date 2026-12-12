---
title: "Commands"
---

Commands are what a key binding or a window rule runs. This is the v1 set.

`udspace --list-commands` prints this list, and `udspace <command> --help` describes one command.
The last column says when a command fails, which decides what [`&&` and `||`](#joining-commands)
run after it.

## Focus and movement

| Command | What it does | Fails when |
| --- | --- | --- |
| `focus (left\|down\|up\|right)` | Focus the nearest window in that direction. Floating windows count too: for the move, each stands beside the tiled window under its centre, or the nearest one when the centre is in a gap or off the tiles, in the direction pressed: to its right when the centre is in its right half, to its left otherwise; below it when the centre is in its lower half, above it otherwise. Along an accordion it stands at the accordion's start or end instead. | The focused window is in the fullscreen of the system, or no window or monitor is in that direction. |
| `move (left\|down\|up\|right)` | Move the focused window in that direction. | No window is focused, the focused window floats, or it is at the edge of its workspace. |
| `swap (left\|down\|up\|right)` | Swap the focused window with its neighbour. | No window is focused, the focused window floats, or no window is in that direction. |
| `join-with (left\|down\|up\|right)` | Put the focused window and its neighbour in a new container. | No window is focused, the focused window floats, or no window is in that direction. |
| `split (horizontal\|vertical\|opposite)` | Wrap the focused window in a new container with that orientation. | No window is focused, the focused window floats, or `enable-normalization-flatten-containers` is true. |
| `focus-monitor (left\|down\|up\|right\|next\|prev)` | Focus another monitor. | No monitor shows the focused workspace, or no monitor is there. |
| `move-mouse (monitor-lazy-center\|monitor-force-center\|window-lazy-center\|window-force-center)` | Move the mouse pointer to the centre of the focused monitor or window. The lazy forms do nothing when the pointer is already inside it. | No monitor shows the focused workspace, or a window form is used and no window is focused. |

## Size and layout

| Command | What it does | Fails when |
| --- | --- | --- |
| `resize (smart\|width\|height) (+N\|-N\|N)` | Grow, shrink or set the size of the focused window, in pixels. | No window is focused, the focused window floats, no monitor shows the focused workspace, or no neighbour can give or take space in that direction. |
| `balance-sizes` | Give all windows in the workspace equal size. | Never. |
| `layout (tiles\|accordion\|horizontal\|vertical\|floating\|tiling)...` | Set the layout. With several names, switch to the one after the current. | No window is focused, a container layout is asked for a floating window on a workspace with no tiled window, or the orientation of a nested container is fixed by the config. |
| `fullscreen` | Toggle fullscreen for the focused window inside its workspace. | No window is focused. |
| `flatten-workspace-tree` | Reset the workspace to a single flat container. | Never. |

## Workspaces and monitors

| Command | What it does | Fails when |
| --- | --- | --- |
| `workspace <name>` | Switch to a workspace. On the focused workspace, switch between its windows in the full screen of macOS and its other windows. | Never. |
| `workspace-back-and-forth` | Switch to the previously focused workspace. | No other workspace was focused before. |
| `move-node-to-workspace <name>` | Send the focused window to a workspace. | No window is focused. |
| `move-node-to-monitor [--wrap-around] (left\|down\|up\|right\|next\|prev)` | Send the focused window to another monitor. | No window is focused, no monitor shows the focused workspace, or no monitor is there. |
| `move-workspace-to-monitor [--wrap-around] (next\|prev)` | Move the focused workspace to another monitor. | No monitor shows the focused workspace, no monitor is there, or the config pins the workspace to another monitor. |
| `summon-workspace <name>` | Bring a workspace to the focused monitor. | No monitor shows the focused workspace, or the config pins the workspace to another monitor. |

## Windows

| Command | What it does | Fails when |
| --- | --- | --- |
| `close` | Close the focused window, the way its close button does: the application may still ask about unsaved work. | No window is focused. |
| `close-all-windows-but-current` | Close every other window in the workspace. | No window is focused. |

## UDSpace itself

| Command | What it does | Fails when |
| --- | --- | --- |
| `mode <name>` | Activate a binding mode. | The config has no mode with that name. |
| `reload-config` | Reload the config file. A file with problems is not loaded and the running config stays. | Never: the file is read after the whole command text has run, and a file with problems is reported on its own. |
| `run-callback [--for-every-window] on-window-detected` | Run the window rules again, for the focused window or for every window, and say how many windows a rule changed. | Without `--for-every-window`, no window is focused. |

## An example of every command

A binding for each command. The keys are only examples.

```toml
[mode.main.binding]
    # Focus and movement
    alt-h = 'focus left'
    alt-shift-h = 'move left'
    alt-ctrl-h = 'swap left'
    alt-shift-ctrl-h = 'join-with left'
    alt-v = 'split vertical'
    alt-period = 'focus-monitor next'
    alt-m = 'move-mouse window-lazy-center'

    # Size and layout
    alt-equal = 'resize smart +50'
    alt-minus = 'resize width -50'
    alt-0 = 'resize height 400'
    alt-b = 'balance-sizes'
    alt-slash = 'layout tiles horizontal vertical'
    alt-t = 'layout floating tiling'
    alt-f = 'fullscreen'
    alt-r = 'flatten-workspace-tree'

    # Workspaces and monitors
    alt-1 = 'workspace 1'
    alt-tab = 'workspace-back-and-forth'
    alt-shift-1 = 'move-node-to-workspace 1'
    alt-shift-period = 'move-node-to-monitor --wrap-around next'
    alt-shift-tab = 'move-workspace-to-monitor --wrap-around next'
    alt-s = 'summon-workspace mail'

    # Windows
    alt-q = 'close'
    alt-shift-q = 'close-all-windows-but-current'

    # UDSpace itself
    alt-shift-semicolon = 'mode service'
    alt-shift-r = 'reload-config'
    alt-ctrl-r = 'run-callback --for-every-window on-window-detected'

[mode.service.binding]
    # Several commands in one binding run in order.
    esc = ['reload-config', 'mode main']
```

`run-callback` confirms in the [message panel](../menu-bar/#the-message-panel) how many windows
a rule moved or changed, for example `Window rules applied: 3 windows changed`. Run from the
command line, it prints the same line in the terminal and shows no panel. A window rule whose
`run` holds `run-callback` does not start the rules again from inside themselves; the message
panel says so.

## Joining commands

One command text may join several commands:

- `a && b` runs `b` only when `a` succeeded;
- `a || b` runs `b` only when `a` failed;
- `a ; b` runs `b` whatever happened.

`&&` and `||` have the same precedence and are read left to right; `;` binds weaker than both.
There are no brackets. Each command looks at the result of the text before it, and a command that
is skipped leaves that result as it was. The result of the whole text is the result of the last
command that ran. Joining works in key bindings, in the `run` of a window rule, in the callbacks
and on the [command line](../cli/).

```toml
[mode.main.binding]
    # At the edge of the workspace, go to the monitor on the right instead.
    alt-l = 'focus right || focus-monitor right'
    # Send the window to workspace 2 and follow it there.
    alt-shift-2 = 'move-node-to-workspace 2 && workspace 2'
    # A list runs its items one after the other, like `;`.
    esc = ['reload-config', 'mode main']
```

A failure that a later `||` handles is not reported. A text that cannot be read, such as an
operator without a command on one side or an unknown command, is a problem of the config,
reported with its line like any other.

## How directional commands work

`left` and `right` act in the nearest horizontal container around the focused window; `up` and
`down` act in the nearest vertical one.

- **`focus`** goes to the neighbour in that direction. Entering a container across its orientation
  it picks the window used last there. At the edge of the workspace it continues on the monitor in
  that direction.
- **`move`** passes a neighbouring window, enters a neighbouring container, or leaves its own
  container at the end. When no container around the window has that orientation, the rest of the
  workspace is put in one container and the window gets the side you chose.
- **`swap`** exchanges the focused window with the one `focus` would reach. Sizes stay with the
  places.
- **`join-with`** puts the focused window and its neighbour in a new container, arranged across
  the direction. A neighbouring container takes the window in.
- **`split`** gives the focused window a container of its own. It needs
  `enable-normalization-flatten-containers = false`; otherwise use `join-with`.

These commands work on tiled windows. On a floating window they change nothing and say so.

## How size and layout commands work

- **`resize`** takes pixels: `+50` grows, `-50` shrinks, `50` sets the size. `width` and `height`
  name the direction; `smart` uses the direction of the container around the window. The
  neighbours share the difference in proportion to their sizes, and each keeps at least one
  pixel. Sizes are stored as shares, so they scale with the monitor.
- **`balance-sizes`** gives every window on the workspace an equal share of its container.
- **`layout`** takes one or more names and applies the first one that does not describe the
  focused window yet. Repeating `layout tiles horizontal vertical` therefore switches to tiles
  and then turns the container each time; `layout floating tiling` takes a window out of the
  tiles and puts it back. With a floating window focused, `tiles`, `accordion`, `horizontal`
  and `vertical` change the container of the tiled window under it.
- **`fullscreen`** makes the focused window cover its monitor, without gaps, and ends that when
  repeated. One window per workspace can be fullscreen. The window stays on the desktop with the
  others, and switching workspaces is instant.
- **The full screen of macOS**, from the green button of a window or from the **View** menu, is
  another thing: macOS gives the window a desktop of its own and slides to it. UDSpace leaves such
  a window out of the tiles but keeps it on its workspace. Switching to that workspace brings its
  desktop; switching to another workspace brings the desktop back, also when that workspace is
  empty. When the window leaves the full screen, it returns to its place. `workspace <name>` with
  the workspace that is focused already switches between such a window and the other windows
  there: from the full-screen window to the window focused last, which brings the desktop back,
  and from that window to the full-screen window again. With several full-screen windows on the
  workspace, repeating the command goes through each of them before returning to the other
  windows.
- **`flatten-workspace-tree`** removes all nested containers: every window sits directly on the
  workspace with an equal share.

While `enable-normalization-opposite-orientation-for-nested-containers` is true, only the
outermost container of a workspace can change orientation; nested ones follow it.
