---
title: "Window rules"
---

A window rule runs commands when UDSpace first sees a window. The most common use is sending each
application to its own workspace.

```toml
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'
```

Rules are checked in the order they appear in the file.

- Checking stops at the first rule that matches. Add `check-further-callbacks = true` to a rule to
  go on to the rules after it.
- `run` is one command or a list of commands. They act on the detected window, not on the focused
  one, and focus does not follow the window.
- Rules run once for each window. Changing its title later does not run them again.
- A rule without conditions matches every window.
- A regular expression that is not valid is reported by `udspace --check-config`.

## Conditions

All conditions in one rule must match.

| Key | Matches when |
| --- | --- |
| `if.app-id` | The application's identifier equals this value (on macOS, the bundle identifier; on Linux, the name of its `.desktop` file or its window class). |
| `if.app-name-regex-substring` | The application name contains a match for this regular expression (case-insensitive). |
| `if.window-title-regex-substring` | The window title contains a match for this regular expression (case-insensitive). |
| `if.workspace` | The window appeared on this workspace. |
| `if.during-startup` | `true`: only while UDSpace is starting. `false`: only after. |

## An example of every condition

A rule for each condition, and one that combines them.

```toml
# By the identifier of the application.
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace mail'

# By a part of the name of the application.
[[on-window-detected]]
if.app-name-regex-substring = 'calendar|reminders'
run = 'move-node-to-workspace plan'

# By a part of the title of the window.
[[on-window-detected]]
if.window-title-regex-substring = '^Picture in Picture$'
run = 'layout floating'

# By the workspace the window appeared on.
[[on-window-detected]]
if.workspace = 'scratch'
run = 'layout floating'

# Only for windows that were open before UDSpace started.
[[on-window-detected]]
if.during-startup = true
if.app-id = 'com.apple.Notes'
run = 'move-node-to-workspace notes'

# Several conditions, several commands, and the rules after this one are checked too.
[[on-window-detected]]
if.app-id = 'com.apple.Terminal'
if.window-title-regex-substring = 'ssh'
check-further-callbacks = true
run = ['layout tiling', 'move-node-to-workspace 2']
```

## Finding an application's identifier

Click a window of the application and run:

```sh
udspace focused-app-id
```

It prints the identifier exactly as `if.app-id` compares it. On macOS this also works without
UDSpace running:

```sh
osascript -e 'id of app "Mail"'
```

## One file for macOS and Linux

An application has a different identifier on each platform. Write a rule for each identifier; a
rule for an identifier that does not exist on a platform simply never matches there, and loads
without a problem.

```toml
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'

[[on-window-detected]]
if.app-id = 'org.gnome.Evolution'
run = 'move-node-to-workspace M'
```

Rules for one platform only can also go in `[[platform.macos.on-window-detected]]` or
`[[platform.linux.on-window-detected]]`; they are checked after the shared rules. See
[One file for macOS and Linux](../configuration/#one-file-for-macos-and-linux).

## Finding an application's identifier on Linux

On GNOME the identifier of an application is the name of its `.desktop` file without
`.desktop`, such as `org.gnome.Nautilus` for `org.gnome.Nautilus.desktop`. An application that
has no `.desktop` file of its own is known by the identifier it gives its windows. An X11
application with no `.desktop` file has no identifier of its own: its window class stands in,
such as `XTerm`.

`udspace list-windows --json` shows the identifier of every open window as `app-id`.

```sh
udspace list-windows --json
```

## Applying rules to windows that are already open

```toml
[mode.main.binding]
    ctrl-alt-r = 'run-callback --for-every-window on-window-detected'
```

## Which windows are tiled

UDSpace decides how to treat a window from what its application says about it.

| Treatment | Windows |
| --- | --- |
| Tiled | Ordinary windows that can be resized. |
| Floating | Dialogs, panels such as the one for opening a file, windows of a fixed size such as a calculator, the small picture-in-picture window a browser opens for a call or a video, and ordinary windows of apps without a Dock icon, such as a menu-bar app's settings or reminder window. |
| Left alone | Lists of suggestions, tooltips and other popups an application draws as windows, and the panels and popovers of apps without a Dock icon. They are not listed by `udspace list-windows`. |

To change the treatment of a window, add a rule:

```toml
# Tile a window that floats.
[[on-window-detected]]
if.app-id = 'com.apple.calculator'
run = 'layout tiling'

# Float a window that is tiled.
[[on-window-detected]]
if.app-id = 'com.apple.Stickies'
run = 'layout floating'
```

When UDSpace treats a window wrongly, click the window and run:

```sh
udspace dump-windows
```

It prints what the application says about each of its windows and how UDSpace treats it. Attach
the output to a bug report. It contains window titles; remove any you do not want to share.
