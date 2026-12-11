---
title: "Linux"
---

:::caution
Linux support is planned, not implemented. This page describes the approach and what will differ
from macOS. It is tracked in
[milestone M5](https://github.com/VasylHerman/UDSpace/milestones).
:::

## Target

Ubuntu Desktop with its default GNOME session on Wayland: the current and the previous LTS release.

## How it will work

On Wayland only the desktop shell can move other applications' windows, so UDSpace on Linux has two
parts:

- the **UDSpace process**, the same Rust core as on macOS, which holds the window tree and makes
  every decision;
- a small **GNOME Shell extension**, which tells the process what happens (a window opened, a key
  was pressed, a monitor was plugged in) and carries out what it is told (put this window here,
  focus that one, hide these).

The extension contains no tiling logic. A proof of concept on Ubuntu 26.04 confirmed this approach.
A window of a workspace that is not shown is minimized, so it stays in the window switcher and the
overview; picking it there shows its workspace.

## Workspaces on GNOME

Each monitor shows one UDSpace workspace, as on macOS. Switching the workspace of one monitor
leaves the windows of the other monitors where they are.

- A window of a workspace that is not shown is minimized, without the animation. Its application
  sees it minimized: some applications pause video or stop drawing until it is shown again.
- A hidden window stays in the window switcher and in the overview. Picking it there shows its
  workspace on its monitor and focuses it. An application that shows its own hidden window,
  without your picking it, does not bring it over the workspace you are looking at: UDSpace
  hides it again.
- Switching a monitor to an empty workspace keeps the focus on that monitor, so the next window
  you open appears there.
- A window you minimize yourself stays minimized when its workspace is shown again.
- When UDSpace quits or the extension is turned off, every window it hid is shown again. UDSpace
  hides them again when it is back.

GNOME's own workspaces are left alone: UDSpace never moves a window to another GNOME workspace and
never switches between them. UDSpace workspaces take their place, so one GNOME workspace is
enough: in Settings, under Multitasking, choose a fixed number of workspaces and set it to 1.

## What will differ from macOS

| Topic | macOS | Linux |
| --- | --- | --- |
| `alt` modifier | Option | Alt |
| `cmd` modifier | Command | Super |
| `if.app-id` | bundle identifier, for example `com.apple.mail` | application identifier, for example `org.gnome.Nautilus` |
| Permission | Accessibility | enabling the shell extension |
| Status icon | menu bar | top bar |
| Install | Homebrew | `.deb` package |

## One config for both

A window rule whose `if.app-id` does not exist on the current platform never matches, so rules for
both systems can live in one file. Settings and bindings that must differ go in `[platform.macos]`
and `[platform.linux]` tables, which override the top level on that platform only.

## Key bindings on GNOME

The bindings of the active mode work everywhere in the session, as on macOS: the extension takes
each key combination from GNOME Shell and gives it back when the mode changes, the config is
reloaded, UDSpace quits or the extension is turned off. `alt` is Alt and `cmd` is Super. The
bindings work on the desktop, not in the overview and not while a menu of the top bar is open.

## Shortcut conflicts

GNOME has its own shortcuts, and some collide with bindings in your config: `alt-tab` switches
applications and `alt-shift-tab` switches back. GNOME Shell keeps a combination it uses itself,
and a shortcut of the settings service, such as the one that locks the screen, would act
together with UDSpace.

UDSpace shows a notification for each collision with the name of the GNOME shortcut, as the
keyboard settings show it, and offers to turn the shortcuts off:

- **Turn the GNOME shortcuts off** removes only the colliding combination from the shortcut:
  `alt-tab` goes to UDSpace and `Super+Tab` still switches applications.
- The shortcut is off only while UDSpace runs. When UDSpace quits or the extension is turned off,
  including when it is removed, every shortcut it turned off is given back. If you changed the
  shortcut meanwhile, your change stays and the combination is added back to it.
- The choice is kept in `~/.local/state/udspace/gnome-shortcuts.json`, so you are asked once.
  To be asked again, turn the extension off, delete the file, and turn the extension on: the
  extension reads the file when it is turned on.

A combination GNOME Shell keeps that no setting names, such as one bound by another extension,
is reported as taken; choose another combination for it in a `[platform.linux]` table.
