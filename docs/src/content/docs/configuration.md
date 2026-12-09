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
when the file changes, and the `reload-config` command reloads it on demand.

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
| `start-at-login` | boolean | Start UDSpace when you log in. |
| `after-startup-command` | list of commands | Commands to run once UDSpace has started. |
| `default-root-container-layout` | `'tiles'` or `'accordion'` | Layout of a new workspace. |
| `default-root-container-orientation` | `'horizontal'`, `'vertical'` or `'auto'` | Orientation of a new workspace. `'auto'` is horizontal on wide monitors and vertical on tall ones. |
| `accordion-padding` | integer (pixels) | How much of the neighbouring windows shows in the accordion layout. |
| `enable-normalization-flatten-containers` | boolean | Remove containers that hold a single child. |
| `enable-normalization-opposite-orientation-for-nested-containers` | boolean | Give a nested container the opposite orientation of its parent. |
| `persistent-workspaces` | list of names | Workspaces that exist even when they are empty. |
| `automatically-unhide-macos-hidden-apps` | boolean | Undo the system "Hide" action (Cmd-H) straight away. |
| `on-focused-monitor-changed` | list of commands | Commands to run when focus moves to another monitor. |
| `on-mode-changed` | list of commands | Commands to run when the binding mode changes. |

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
are in pixels.

## Key mapping

```toml
[key-mapping]
    preset = 'qwerty'
```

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

A binding is written as modifiers and one key joined with `-`. The modifiers are `cmd`, `alt`,
`ctrl` and `shift`. The value is one command, or a list of commands that run in order. All commands
are listed in [Commands](../commands/).
