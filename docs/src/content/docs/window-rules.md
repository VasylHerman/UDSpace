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
| `if.app-id` | The application's identifier equals this value (on macOS, the bundle identifier). |
| `if.app-name-regex-substring` | The application name contains a match for this regular expression (case-insensitive). |
| `if.window-title-regex-substring` | The window title contains a match for this regular expression (case-insensitive). |
| `if.workspace` | The window appeared on this workspace. |
| `if.during-startup` | `true`: only while UDSpace is starting. `false`: only after. |

## Finding an application's identifier on macOS

```sh
osascript -e 'id of app "Mail"'
```

## Applying rules to windows that are already open

```toml
[mode.main.binding]
    ctrl-alt-r = 'run-callback --for-every-window on-window-detected'
```
