---
title: "Linux"
---

UDSpace runs on Ubuntu Desktop, in its default GNOME session on Wayland. This page takes you from
installing it to a setup of your own, then explains what works differently from macOS.

## Supported versions

| Ubuntu | GNOME Shell | Package | Checked |
| --- | --- | --- | --- |
| 24.04 LTS | 46 | `amd64`, `arm64` | in a virtual machine |
| 26.04 LTS | 50 | `amd64`, `arm64` | in a virtual machine |

This table is updated with each release. What the checks cover:

- Both versions were checked in virtual machines, in a GNOME session without a screen.
- The `arm64` package was installed and run there. The `amd64` package is built the same way,
  but has not been run yet.
- Not tried yet on a real desktop: a real login and logout, the lock screen, real monitors, and
  how the top-bar icon and the notifications look.
- The Ubuntu session on Xorg has not been tried.

## Set it up

### 1. Install the package

Each release has a `.deb` package for each architecture on the
[releases page](https://github.com/VasylHerman/UDSpace/releases). Download the one for your
machine (`dpkg --print-architecture` tells which) and install it:

```sh
sudo apt install ./udspace_<version>_"$(dpkg --print-architecture)".deb
```

The package installs the `udspace` command and the GNOME Shell extension. [Install](../install/#ubuntu-deb)
says where they go, how to update and how to remove them.

### 2. Turn on the extension

On Wayland only GNOME Shell can move the windows of other applications, so UDSpace needs its
GNOME Shell extension, as it needs a permission on macOS. Log out and log in again, so that GNOME
Shell finds the new extension, then turn it on:

```sh
gnome-extensions enable udspace@vasylherman.github.io
```

The icon of UDSpace appears in the top bar, on the right: `UD`, dimmed. Its menu says that it
waits for UDSpace to start.

### 3. Start UDSpace

```sh
udspace &
```

Your open windows are arranged side by side, and the icon shows `1`: the name of the active
workspace. UDSpace started this way stops when you close that terminal; step 4 makes it start with
your session.

Until you write a config, UDSpace uses the built-in one, with the keys listed in
[Getting started](../getting-started/#2-try-the-built-in-keys). `alt` is the Alt key. Two of them,
`alt-tab` and `alt-shift-tab`, collide with shortcuts of GNOME, so a notification offers to turn
those shortcuts off while UDSpace runs; see [Shortcut conflicts](#shortcut-conflicts).

GNOME has its own workspaces, and UDSpace leaves them alone. One is enough: in Settings, under
Multitasking, choose a fixed number of workspaces and set it to 1. See
[Workspaces on GNOME](#workspaces-on-gnome).

### 4. Write your config

Click the icon and choose **Open config**. The first time, UDSpace writes the built-in config to
`~/.config/udspace/udspace.toml` and opens it in the application GNOME opens text files with.

A file of your own replaces the built-in config as a whole: bindings you leave out do not exist.
This small config is a complete one:

```toml
config-version = 2
start-at-login = true

[mode.main.binding]
    alt-h = 'focus left'
    alt-j = 'focus down'
    alt-k = 'focus up'
    alt-l = 'focus right'

    alt-shift-h = 'move left'
    alt-shift-j = 'move down'
    alt-shift-k = 'move up'
    alt-shift-l = 'move right'

    alt-1 = 'workspace 1'
    alt-2 = 'workspace 2'
    alt-shift-1 = 'move-node-to-workspace 1'
    alt-shift-2 = 'move-node-to-workspace 2'

# Files always opens on workspace 2.
[[on-window-detected]]
if.app-id = 'org.gnome.Nautilus'
run = 'move-node-to-workspace 2'
```

With `start-at-login = true`, UDSpace starts with your session from the next login; see
[Starting with the session](#starting-with-the-session).

A window rule names an application by its identifier, which on Linux is not the one of macOS. To
see the identifier of a window, run this and click the window within three seconds:

```sh
sleep 3; udspace focused-app-id
```

[Finding an application's identifier on Linux](../window-rules/#finding-an-applications-identifier-on-linux)
explains where it comes from.

### 5. Save, and look at the top bar

UDSpace loads the file about a second after you save it. When the file has a problem, the config
that was running stays, the icon shows `!`, and its menu says what is wrong. This command prints
every problem with its line and column:

```sh
udspace --check-config
```

From here, [Configuration](../configuration/), [Commands](../commands/) and
[Window rules](../window-rules/) apply as on macOS, with the differences below.

## What differs from macOS

| Topic | macOS | Linux |
| --- | --- | --- |
| `alt` modifier | Option | Alt |
| `cmd` modifier | Command | Super |
| `if.app-id` | bundle identifier, for example `com.apple.mail` | application identifier, for example `org.gnome.Nautilus` |
| Permission | Accessibility | turning the shell extension on |
| Status icon | menu bar | top bar |
| Shortcuts of the system | rarely in the way | some collide, see [Shortcut conflicts](#shortcut-conflicts) |
| Windows of a workspace not shown | moved out of sight | minimized, see [Workspaces on GNOME](#workspaces-on-gnome) |
| Install | Homebrew | `.deb` package |

## How it works

UDSpace on Linux has two parts:

- the **UDSpace process**, the same Rust core as on macOS, which holds the window tree and makes
  every decision;
- a small **GNOME Shell extension**, which tells the process what happens (a window opened, a key
  was pressed, a monitor was plugged in) and carries out what it is told (put this window here,
  focus that one, hide these).

The extension contains no tiling logic. Without the process it does nothing, and its icon waits
for UDSpace to start.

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

## The pointer on GNOME

Tiled windows follow the pointer as on macOS:

- **Drag a tiled window onto another** and let go: the two change places. Let go on another
  monitor and the window moves to the workspace shown there. Let go anywhere else and it goes
  back to its place.
- **Pull an edge of a tiled window**: its neighbour on that side gives or takes the room when you
  let go of the button. The neighbour does not follow the edge while you pull it.
- While you hold a window, UDSpace leaves it where you put it.

This works however GNOME lets you take a window: by its title bar, by an edge, or anywhere with
Super held. A move or a resize started from the window menu with the keyboard is not read: the
window goes back to its place.

With `[focus-follows-mouse] enabled = true`, the window under the pointer gets focus once the
pointer comes to rest on it, about a tenth of a second later. Focus stays where it is while a
button is held, while a menu of the top bar, the overview or a dialog of GNOME Shell is open, and
when a menu or another window is in front of the window under the pointer.

## Starting with the session

With `start-at-login = true` in the config, UDSpace starts each time you log in. It sets this up
itself when it starts and whenever the config is reloaded: it writes a systemd user service,
`~/.config/systemd/user/udspace.service`, that runs the `udspace` program it was started from,
and enables it for your graphical session. With `false` it disables the service and removes it
again. A `udspace.service` there that UDSpace did not write, or cannot read, is left alone, and
the menu of the top-bar icon says so.

The service starts when your GNOME session has started and stops when you log out. If UDSpace
stops by a fault, the service starts it again after two seconds; if you choose **Quit** in the
menu, it stays stopped until the next login. Control it with `systemctl --user`:

```sh
systemctl --user status udspace     # is it running, and its last lines of output
systemctl --user stop udspace       # stop it until the next login
systemctl --user start udspace      # start it again
journalctl --user -u udspace        # everything it wrote
```

What survives:

- **Stopping UDSpace.** However it stops, the extension shows every window UDSpace hid and gives
  back every key combination, so every window stays usable. When UDSpace starts again, it puts
  every window back on its workspace and monitor; see
  [The saved layout](../files/#the-saved-layout). UDSpace writes the layout right after each
  change, so only a change made in the last moment before it was killed can be lost.
- **Logging out and in.** UDSpace starts again with the session. Each monitor shows the workspace
  it showed before, and each workspace stays on its monitor. Logging out ends every application,
  and GNOME does not open them again, so there are no windows of the last session to put back:
  the windows you open go where your [window rules](../window-rules/) put them. The same is true
  of a restart of GNOME Shell on Wayland: it ends every application, X11 ones too.
- **Locking the screen.** The extension stays on while the screen is locked, so every window should
  stay where it is and nothing should flicker when you unlock. Its icon is hidden on the lock
  screen, and its key bindings do not work there. This has not been tried on a real lock screen
  yet.
- **Turning the extension off and on.** Every hidden window is shown while it is off; once it is
  back, UDSpace hides them again.

## One config for both

A window rule whose `if.app-id` does not exist on the current platform never matches, so rules for
both systems can live in one file. Settings and bindings that must differ go in `[platform.macos]`
and `[platform.linux]` tables, which override the top level on that platform only. See
[One file for macOS and Linux](../configuration/#one-file-for-macos-and-linux).
