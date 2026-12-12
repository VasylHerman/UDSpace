---
title: "Configuration"
---

UDSpace reads one TOML file:

```text
~/.config/udspace/udspace.toml
```

If `XDG_CONFIG_HOME` is set to an absolute path, the file is
`$XDG_CONFIG_HOME/udspace/udspace.toml` instead. To print the path UDSpace uses on your machine:

```sh
udspace --config-path
```

The file may be a symlink, so you can keep it in a dotfiles repository. UDSpace reloads the config
within about a second of every save, and the `reload-config` command reloads it on demand. When
the saved file has problems, the running config stays and the
[menu-bar icon](../menu-bar/) shows `!` until the file is fixed.

## Check your config

```sh
udspace --check-config
```

This reads the config and prints either a short summary or every problem it finds, each with the
file, line and column:

```text
udspace.toml:2:21: `accordion-padding` must be an integer, found a string
udspace.toml:7:5: unknown key `gaps.inner.diagonal`
```

To check a file somewhere else, pass its path: `udspace --check-config path/to/file.toml`.

UDSpace is strict: an unknown key or a value of the wrong type is a problem, never ignored. When a
config has problems, UDSpace keeps using the last config that loaded. When there is no config
file, it uses a built-in config with a `main` and a `service` mode.

## Settings

A setting you leave out keeps its default.


| Key | Type | Meaning |
| --- | --- | --- |
| `config-version` | integer | Config format version. Must be `2` when present. |
| `start-at-login` | boolean | Start UDSpace when you log in. UDSpace adds itself to, or removes itself from, the login items of macOS, or enables or disables its systemd user service on Linux (see [Starting with the session](../linux/#starting-with-the-session)), when it starts and whenever the config is reloaded. |
| `show-message-panel` | boolean | Confirm a reload of the config, a pause or resume, and a new run of the window rules, in a small panel at the top of the screen. See [the message panel](../menu-bar/#the-message-panel). `false` switches it off. |
| `after-startup-command` | list of commands | Commands to run once UDSpace has started. |
| `default-root-container-layout` | `'tiles'` or `'accordion'` | Layout of a new workspace. |
| `default-root-container-orientation` | `'horizontal'`, `'vertical'` or `'auto'` | Orientation of a new workspace. `'auto'` is horizontal on wide monitors and vertical on tall ones. |
| `accordion-padding` | integer (pixels) | How much of the neighbouring windows shows in the accordion layout. |
| `enable-normalization-flatten-containers` | boolean | Remove containers that hold a single child. |
| `enable-normalization-opposite-orientation-for-nested-containers` | boolean | Give a nested container the opposite orientation of its parent. |
| `persistent-workspaces` | list of names | Workspaces that exist even when they are empty. |
| `automatically-unhide-macos-hidden-apps` | boolean | Undo the system "Hide" action (Cmd-H) straight away. When `false`, the windows of a hidden application leave the layout and return to their places when it is shown again. |
| `on-focused-monitor-changed` | list of commands | Commands to run when focus moves to another monitor. |
| `on-mode-changed` | list of commands | Commands to run when the binding mode changes. |

## An example of every setting

Each setting with an example value. These are the defaults, except `start-at-login`,
`after-startup-command` and `persistent-workspaces`.

```toml
config-version = 2
start-at-login = true
show-message-panel = true
after-startup-command = ['workspace 1']
default-root-container-layout = 'tiles'
default-root-container-orientation = 'auto'
accordion-padding = 30
enable-normalization-flatten-containers = true
enable-normalization-opposite-orientation-for-nested-containers = true
persistent-workspaces = ['1', '2', '3', 'mail']
automatically-unhide-macos-hidden-apps = false
on-focused-monitor-changed = ['move-mouse monitor-lazy-center']
on-mode-changed = []
```

## Layouts

A workspace is a tree of containers. Each container has a layout and an orientation, and you
change them with the `layout` command.

| Layout | How windows are arranged |
| --- | --- |
| `tiles` | Side by side, each with its own share of the space. |
| `accordion` | Stacked on top of each other, each filling the container. Neighbours of the window on top peek out by `accordion-padding`. |

| Orientation | Direction |
| --- | --- |
| `horizontal` | Left to right. |
| `vertical` | Top to bottom. |

- Windows in a `tiles` container never overlap, and together with the gaps they fill the
  container to the last pixel.
- A new window takes an equal share. `resize` changes shares, not fixed sizes, so a layout keeps
  its proportions when the monitor changes.
- `fullscreen` makes one window cover the whole monitor area, ignoring the outer gaps.

## Gaps

```toml
[gaps]
    inner.horizontal = 3
    inner.vertical =   3
    outer.left =       3
    outer.bottom =     3
    outer.top =        3
    outer.right =      3
```

`inner` gaps are between windows; `outer` gaps are between windows and the monitor edge. All values
are in pixels. When the outer gaps of two opposite sides do not fit on a monitor, both are left out
there. A gap can also be a list that gives one value per monitor; see
[Multiple monitors](../monitors/).

## Key mapping

```toml
[key-mapping]
    preset = 'qwerty'
```

## Focus follows mouse

```toml
[focus-follows-mouse]
    enabled = true
```

With this setting the window under the pointer gets focus without a click, once the pointer
comes to rest on it. It is off by default.

- Nothing happens while a button of the mouse is held, while a menu is open under the pointer,
  or in the menu bar.
- Only windows in sight are found. Where windows overlap, as in an accordion, the focused one
  keeps focus.
- A pointer that does not move changes nothing, so focus you set from the keyboard stays.

## Bindings and modes

Bindings live in modes. The `main` mode is required and is active on start.

```toml
[mode.main.binding]
    alt-h = 'focus left'
    alt-shift-h = 'move left'
    alt-1 = 'workspace 1'
    alt-shift-semicolon = 'mode service'

[mode.service.binding]
    esc = ['reload-config', 'mode main']
```

A binding is written as modifiers and one key joined with `-`, such as `alt-shift-h`. The value is
one command, or a list of commands that run in order, like `;`. Commands can also be joined with
`&&`, `||` and `;`, as in `'focus right || focus-monitor right'`; see
[Joining commands](../commands/#joining-commands). All commands are listed in
[Commands](../commands/).

A key combination can be bound once in a mode; the order of the modifiers does not matter, so
`alt-shift-h` and `shift-alt-h` are the same combination. A `mode` command must name a mode that
the config defines.

Only the bindings of the active mode are live: in the `service` mode above, `alt-h` does nothing
and `esc` returns to `main`. If the active mode is gone after `reload-config`, `main` becomes
active.

### When a binding does not work

- **Another application holds the combination.** macOS gives a combination to one application.
  UDSpace prints the bindings macOS refused when it starts and when the mode changes. Choose
  another combination, or free it in the other application.
- **GNOME holds the combination.** On Linux, UDSpace shows a notification with the GNOME
  shortcut that holds it and offers to turn that shortcut off while UDSpace runs; see
  [Shortcut conflicts](../linux/#shortcut-conflicts).
- **An application has locked keyboard input.** Password fields do this, and some terminals have
  a setting for it. While it lasts, no key binding of any application works. Leave the password
  field, or switch that setting off. This command shows whether input is locked now:

  ```sh
  ioreg -l -w 0 | grep -c kCGSSessionSecureInputPID
  ```

  It prints `0` when input is not locked.
- **A binding without modifiers takes the key away from typing.** In a mode that binds `f`, the
  key `f` types nothing in any application until you leave that mode. Keep such bindings in a
  mode you enter and leave, not in `main`.

To see what UDSpace prints, start it from a terminal with `udspace` instead of `open -a UDSpace`.

## Callbacks

Three settings run commands when something happens.

```toml
after-startup-command = ['workspace 1']
on-focused-monitor-changed = ['move-mouse monitor-lazy-center']
on-mode-changed = []
```

- `after-startup-command` runs once, after UDSpace has found the monitors and windows.
- `on-focused-monitor-changed` runs when focus is on another monitor than before. Switching
  workspaces on the same monitor does not run it.
- `on-mode-changed` runs after the `mode` command activated another mode.

A callback cannot start itself: what its own commands change does not run it again.

## One file for macOS and Linux

One config file can serve a Mac and a Linux machine. Settings, bindings and rules at the top
of the file apply on both. The tables `[platform.macos]` and `[platform.linux]` hold what differs,
and only the table of the platform UDSpace runs on is used.

```toml
# Shared by both platforms.
accordion-padding = 30

[mode.main.binding]
    alt-h = 'focus left'
    alt-l = 'focus right'

[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'

[[on-window-detected]]
if.app-id = 'org.gnome.Evolution'
run = 'move-node-to-workspace M'

# Only on macOS.
[platform.macos]
automatically-unhide-macos-hidden-apps = true

# Only on Linux.
[platform.linux]
accordion-padding = 40

[platform.linux.mode.main.binding]
    alt-h = 'focus up'

[[platform.linux.on-window-detected]]
if.app-id = 'org.gnome.Nautilus'
run = 'layout floating'
```

A platform table takes every key of the top of the file except `config-version`.

- A setting in it replaces the value from the top of the file.
- A binding replaces the binding of the same key combination in the same mode, in its place;
  the other bindings of the mode stay. A new binding, and a mode that only the platform table
  names, come after the shared ones.
- A rule is checked after the rules at the top of the file.
- A gap or a workspace pin replaces only the gap or the workspace it names.

`udspace --check-config` checks both tables on either platform, so a mistake in the Linux table
is found on the Mac too. A `mode` command at the top of the file must name a mode that exists on
both platforms, so a file that loads on one machine loads on the other; switch to a mode of one
platform only from that platform's table. A rule for an application that does not exist on a platform never matches there;
see [Window rules](../window-rules/#one-file-for-macos-and-linux).

## Key names

The modifiers are `cmd` `ctrl` `alt` `shift`. On macOS `alt` is Option and `cmd` is Command; on
Linux `alt` is Alt and `cmd` is Super.

A key name refers to the physical key of the QWERTY layout, not to the character it types.

| Keys | Names |
| --- | --- |
| Letters | `a` `b` `c` `d` `e` `f` `g` `h` `i` `j` `k` `l` `m` `n` `o` `p` `q` `r` `s` `t` `u` `v` `w` `x` `y` `z` |
| Digits | `0` `1` `2` `3` `4` `5` `6` `7` `8` `9` |
| Punctuation | `minus` `equal` `period` `comma` `slash` `backslash` `quote` `semicolon` `backtick` `leftSquareBracket` `rightSquareBracket` |
| Editing | `space` `enter` `esc` `backspace` `tab` |
| Arrows | `left` `down` `up` `right` |
| Navigation | `home` `end` `pageUp` `pageDown` `forwardDelete` |
| Function keys | `f1` `f2` `f3` `f4` `f5` `f6` `f7` `f8` `f9` `f10` `f11` `f12` `f13` `f14` `f15` `f16` `f17` `f18` `f19` `f20` |
| Keypad | `keypad0` `keypad1` `keypad2` `keypad3` `keypad4` `keypad5` `keypad6` `keypad7` `keypad8` `keypad9` `keypadClear` `keypadDecimalMark` `keypadDivide` `keypadEnter` `keypadEqual` `keypadMinus` `keypadMultiply` `keypadPlus` |
