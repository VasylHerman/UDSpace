---
title: "Command line"
---

The `udspace` program does two things. Without arguments it starts UDSpace. With a command it
sends that command to the UDSpace that is already running and prints the answer.

```sh
udspace workspace 2
udspace move-node-to-workspace 3
udspace focus left
```

Every [command](../commands/) a key binding can run works here too.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | The command did what it was asked. For joined commands: the last command that ran did. |
| `1` | The command was understood but failed, so it changed nothing. For joined commands: the last command that ran failed, and commands before it may have changed something. The reason is printed. |
| `2` | The command was not understood, or UDSpace is not running. |
| `3` | Only `udspace subscribe`: the event stream was cut. See [Following changes](#following-changes). |

```sh
udspace focus left || echo "nothing to the left"
```

Commands can be joined with `&&`, `||` and `;` as in a key binding; see
[Joining commands](../commands/#joining-commands). Quote the operators, so that the shell passes
them on instead of reading them itself:

```sh
udspace focus right '||' focus-monitor right
```

The exit code is then the result of the whole text: that of the last command that ran. A command
that failed without deciding the result, such as one before `;`, still prints its reason, and what
the commands that ran confirm is printed also when the text fails.

## Queries

A query prints what UDSpace knows and changes nothing.

| Query | What it prints |
| --- | --- |
| `list-windows [--json]` | Every window UDSpace manages. |
| `list-workspaces [--json]` | Every workspace. |
| `list-monitors [--json]` | Every monitor. |
| `focused-app-id [--json]` | The application identifier of the focused window, as `if.app-id` of a [window rule](../window-rules/) matches it. |

Without `--json` there is one line per item, with columns separated by tabs. The first column is
`*` for the focused item.

```sh
udspace list-windows
```

```
*	17230.1	1	TextEdit	Untitled
 	17232.1	1	Dictionary	Dictionary
 	17234.1	5	Terminal	notes
```

- `list-windows`: mark, window identifier, workspace, application, title, and
  `native-fullscreen` last for a window in the full screen of macOS.
- `list-workspaces`: mark, name, monitor that shows it or `-`, number of windows.
- `list-monitors`: mark, name, workspace it shows, size.
- `focused-app-id`: only the application identifier, with no mark. Nothing when no window has
  focus.

## JSON output

With `--json` a query prints a JSON array. The fields below are stable: scripts can rely on
them. New fields may be added.

### list-windows

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | text | Identifier of the window. It changes when UDSpace restarts. |
| `app-id` | text | Identifier of the application, such as `com.apple.TextEdit`. |
| `app-name` | text | Name of the application. |
| `title` | text | Title of the window when UDSpace first saw it. |
| `workspace` | text | Name of the workspace the window is on. |
| `focused` | true or false | Whether it is the focused window. |
| `floating` | true or false | Whether it floats above the tiled windows. |
| `visible` | true or false | Whether its workspace is shown on a monitor. |
| `dialog` | true or false | Whether UDSpace treats it as a dialog. |
| `native-fullscreen` | true or false | Whether it is in the full screen of macOS, on a desktop of its own. |
| `frame` | object | `x`, `y`, `width`, `height` in screen points, from the top-left corner of the main monitor. |

### list-workspaces

| Field | Type | Meaning |
| --- | --- | --- |
| `name` | text | Name of the workspace. |
| `focused` | true or false | Whether it is the active workspace. |
| `visible` | true or false | Whether a monitor shows it. |
| `monitor` | text or null | Name of the monitor that shows it. |
| `windows` | number | Number of tiled and floating windows on it. |

### list-monitors

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | text | Identifier of the monitor. |
| `name` | text | Name of the monitor. |
| `main` | true or false | Whether it is the main monitor. |
| `built-in` | true or false | Whether it is the display built into the computer. |
| `focused` | true or false | Whether it shows the active workspace. |
| `workspace` | text | Name of the workspace it shows. |
| `frame` | object | The whole monitor: `x`, `y`, `width`, `height`. |
| `usable` | object | The part windows may use, without the menu bar and the Dock. |

### focused-app-id

An array with one item, or an empty array when no window has focus.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | text | Identifier of the window, as in `list-windows`. |
| `app-id` | text | Identifier of the application, as `if.app-id` matches it. |
| `app-name` | text | Name of the application. |

## Following changes

`udspace subscribe` keeps running and prints one line of JSON for each change, so a status bar
or a script can follow UDSpace without asking again and again.

```sh
udspace subscribe                  # every kind of event
udspace subscribe workspace mode   # only these kinds
```

| Kind | Printed when |
| --- | --- |
| `focus` | The focused window, its title or its workspace changed. |
| `workspace` | The active workspace, or the workspace a monitor shows, changed. |
| `mode` | The binding mode changed. |

- The first line of each kind asked for is the state now, so a program that starts late is right
  at once. After that a kind is printed only when it changed.
- When several kinds change at once they come in the order of the table above.
- An unknown kind is refused with exit code `2`.
- When UDSpace ends on purpose, from the menu or by a signal, it sends a last line,
  `{"event":"end","version":1}`. The command prints nothing more and exits with `0`.
- When the program that reads the output closes it, as `head` does, the command exits with `0`
  within a second, also when nothing changes.
- When the stream ends without that last line, the command says so on standard error and exits
  with `3`. This subscriber fell too far behind, and was disconnected so that it never slows
  UDSpace down, or UDSpace stopped by a fault. Start it again: the first lines are the state
  now.

```sh
while true; do
  udspace subscribe workspace
  [ $? -eq 3 ] || break   # 3: the stream was cut, start again
done
```

### Event format

Every line is one JSON object with `event`, the kind, and `version`, the version of the format.
The format is at version `1`. New fields may be added within a version; a field that is removed
or changes its meaning comes with a new version.

```json
{"event":"focus","version":1,"window":{"id":"17230.1","app-id":"com.apple.TextEdit","app-name":"TextEdit","title":"Untitled"},"workspace":"1"}
{"event":"workspace","version":1,"workspace":"1","monitors":[{"name":"Built-in Display","workspace":"1"},{"name":"DELL U2720Q","workspace":"5"}]}
{"event":"mode","version":1,"mode":"main"}
```

| Event | Field | Type | Meaning |
| --- | --- | --- | --- |
| `focus` | `window` | object or null | The focused window: `id`, `app-id`, `app-name` and `title`, as in `list-windows`. `null` when no window has focus. |
| `focus` | `workspace` | text | The workspace of the focused window, or the active workspace when no window has focus. |
| `workspace` | `workspace` | text | The active workspace. |
| `workspace` | `monitors` | array | Each monitor from left to right: `name`, and `workspace`, the workspace it shows or `null`. |
| `mode` | `mode` | text | Name of the binding mode. |

## Reporting a window that is treated wrongly

`udspace dump-windows` prints, as JSON, what the application in front says about each of its
windows and how UDSpace treats it. See [Which windows are tiled](../window-rules/#which-windows-are-tiled).

## The fast preset

`udspace preset` applies [the fast preset for macOS](../preset/): it sets up macOS and installs
the config of the preset, and saves what was there first. `udspace preset --undo` puts it back.
Neither needs UDSpace running. On Linux the command says that the preset is for macOS.

## When UDSpace is not running

```
udspace: UDSpace is not running. Start it with `open -a UDSpace`, then try again.
```

A mistake in a command is reported without UDSpace running, so you can check a command first:

```sh
udspace focus sideways
```

```
udspace: `focus`: `sideways` is not a direction: focus (left|down|up|right)
```
