---
title: "Troubleshooting"
---

## UDSpace runs but arranges nothing

UDSpace waits for the permission of macOS that lets it move windows.

```sh
udspace --check-permission
```

- When the permission is missing, start UDSpace with `open -a UDSpace` and follow
  [First start](../install/#first-start). Started by typing `udspace` in a terminal, macOS asks
  for the permission on behalf of the terminal application, not of UDSpace.
- When the switch in System Settings is on and UDSpace still waits, turn the switch off and on
  again. macOS ties the permission to the signature of the application; a build signed with
  another certificate needs the switch set again.
- When the menu bar shows `off`, UDSpace was switched off: choose **Arrange windows again** in
  the menu of the [menu-bar icon](../menu-bar/).

## A key binding does nothing

1. Look at the menu bar. A mode other than `main` is shown after the workspace, as in
   `1 · service`; bindings of other modes do not work until you leave it.
2. A `!` in the menu bar means there is a message at the top of the menu: a config that was not
   loaded, or bindings macOS refused.
3. Run `udspace --check-config`. A config with problems is not loaded, so a binding you just
   added does not exist yet.
4. See [When a binding does not work](../configuration/#when-a-binding-does-not-work) for
   combinations held by another application, locked keyboard input, and bindings without
   modifiers.

To tell a binding that does not fire from a command that does nothing, run the command from a
terminal: `udspace focus left`. It prints why when it changes nothing.

## A window is not tiled, or should not be

Click the window and run:

```sh
udspace dump-windows
```

It prints what the application says about each of its windows and how UDSpace treats it:
tiled, floating or left alone. [Which windows are tiled](../window-rules/#which-windows-are-tiled)
explains the three and shows the rule that changes the treatment of a window.

- A window that floats and should be tiled: a rule with `run = 'layout tiling'`.
- A window that is tiled and should float: a rule with `run = 'layout floating'`.
- A window that does not shrink to its place has a smallest size of its own. It overlaps its
  neighbours; give it more room with `resize` or a workspace of its own.

## A window is gone

A window of a workspace that is not shown is out of sight, not closed.

```sh
udspace list-windows
```

lists every window with its workspace; `udspace workspace <name>` shows it. To have every
window in sight at once, choose **Stop arranging windows** in the menu of the menu-bar icon.

After a forced end of UDSpace, such as `kill -9`, windows can stay out of sight. Start UDSpace
again and it takes them back.

A window in the full screen of macOS is on a desktop of its own. `udspace list-windows` marks it
with `native-fullscreen` in the last column; `udspace workspace <name>` with its workspace brings
it back. UDSpace also finds such windows when it starts.

## The config is not applied

- `udspace --config-path` prints the file UDSpace reads.
- `udspace --check-config` prints every problem with its line and column. UDSpace is strict: an
  unknown key or a value of the wrong type is a problem.
- While the file has problems, the config that was running stays and the menu bar shows `!`.

## The layout is wrong after a restart

UDSpace puts windows back by application and title; see [Files](../files/#the-saved-layout).
Two windows of one application with the same title can change places. To start from a fresh
layout, quit UDSpace and delete `~/.local/state/udspace/layout.json`.

## `UDSpace is not running`

The `udspace` command talks to the running application. Start it with `open -a UDSpace`.

## Report a problem

Open an issue at <https://github.com/VasylHerman/UDSpace/issues> with:

- the output of `udspace --version` and the version of macOS,
- what you did, what you expected and what happened,
- for a window that is treated wrongly, the output of `udspace dump-windows`. It contains
  window titles; remove any you do not want to share.
