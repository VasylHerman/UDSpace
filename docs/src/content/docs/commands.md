---
title: "Commands"
---

Commands are what a key binding or a window rule runs. This is the v1 set.

`udspace --list-commands` prints this list, and `udspace <command> --help` describes one command.

## Focus and movement

| Command | What it does |
| --- | --- |
| `focus (left\|down\|up\|right)` | Focus the nearest window in that direction. |
| `move (left\|down\|up\|right)` | Move the focused window in that direction. |
| `swap (left\|down\|up\|right)` | Swap the focused window with its neighbour. |
| `join-with (left\|down\|up\|right)` | Put the focused window and its neighbour in a new container. |
| `split (horizontal\|vertical\|opposite)` | Wrap the focused window in a new container with that orientation. |
| `focus-monitor (left\|down\|up\|right\|next\|prev)` | Focus another monitor. |
| `move-mouse (monitor-lazy-center\|monitor-force-center\|window-lazy-center\|window-force-center)` | Move the mouse pointer to the centre of the focused monitor or window. The lazy forms do nothing when the pointer is already inside it. |

## Size and layout

| Command | What it does |
| --- | --- |
| `resize (smart\|width\|height) (+N\|-N\|N)` | Grow, shrink or set the size of the focused window, in pixels. |
| `balance-sizes` | Give all windows in the workspace equal size. |
| `layout (tiles\|accordion\|horizontal\|vertical\|floating\|tiling)...` | Set the layout. With several names, switch to the one after the current. |
| `fullscreen` | Toggle fullscreen for the focused window inside its workspace. |
| `flatten-workspace-tree` | Reset the workspace to a single flat container. |

## Workspaces and monitors

| Command | What it does |
| --- | --- |
| `workspace <name>` | Switch to a workspace. |
| `workspace-back-and-forth` | Switch to the previously focused workspace. |
| `move-node-to-workspace <name>` | Send the focused window to a workspace. |
| `move-node-to-monitor [--wrap-around] (left\|down\|up\|right\|next\|prev)` | Send the focused window to another monitor. |
| `move-workspace-to-monitor [--wrap-around] (next\|prev)` | Move the focused workspace to another monitor. |
| `summon-workspace <name>` | Bring a workspace to the focused monitor. |

## Windows

| Command | What it does |
| --- | --- |
| `close` | Close the focused window, the way its close button does: the application may still ask about unsaved work. |
| `close-all-windows-but-current` | Close every other window in the workspace. |

## UDSpace itself

| Command | What it does |
| --- | --- |
| `mode <name>` | Activate a binding mode. |
| `reload-config` | Reload the config file. A file with problems is not loaded and the running config stays. |
| `run-callback [--for-every-window] on-window-detected` | Run the window rules again, for the focused window or for every window, and say how many windows a rule changed. |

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
command line, it prints the same line in the terminal and shows no panel.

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
  tiles and puts it back.
- **`fullscreen`** makes the focused window cover its monitor, without gaps, and ends that when
  repeated. One window per workspace can be fullscreen. The window stays on the desktop with the
  others, and switching workspaces is instant.
- **The full screen of macOS**, from the green button of a window or from the **View** menu, is
  another thing: macOS gives the window a desktop of its own and slides to it. UDSpace leaves such
  a window out of the tiles but keeps it on its workspace. Switching to that workspace brings its
  desktop; switching to another workspace brings the desktop back, also when that workspace is
  empty. When the window leaves the full screen, it returns to its place.
- **`flatten-workspace-tree`** removes all nested containers: every window sits directly on the
  workspace with an equal share.

While `enable-normalization-opposite-orientation-for-nested-containers` is true, only the
outermost container of a workspace can change orientation; nested ones follow it.
