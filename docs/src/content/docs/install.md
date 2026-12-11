---
title: "Install"
---

## Homebrew (macOS)

```sh
brew install --cask vasylherman/tap/udspace
```

This installs `UDSpace.app`, a prebuilt universal application (Apple silicon and Intel), and puts
the `udspace` command on your path. Nothing is compiled, so it does not need Xcode or the Command
Line Tools. UDSpace needs macOS 26 or later. To update:

```sh
brew upgrade --cask udspace
```

Check what you have:

```sh
udspace --version
udspace --config-path
```

## First start

```sh
open -a UDSpace
```

UDSpace arranges the windows of other applications, and macOS allows that only to applications
you approve. On the first start UDSpace shows a dialog that explains this.

1. Click **Open System Settings**. macOS opens the right page with UDSpace in the list, and asks
   once more in a dialog of its own; choose **Open System Settings** there too.
2. Turn on the switch next to UDSpace.

The page is under Privacy & Security. It is called **Device Control and Data Access** on macOS 27
and **Accessibility** on macOS 26. It is not the Accessibility item in the sidebar, and UDSpace
appears in the list only after you clicked the button.

UDSpace notices by itself and continues; you do not need to restart it. To see the state later:

```sh
udspace --check-permission
```

- Start UDSpace with `open -a UDSpace`, not by typing `udspace` in a terminal. From a terminal,
  macOS asks for the permission on behalf of the terminal application.
- The permission survives updates installed through Homebrew, as long as the release is signed
  with the same certificate. UDSpace is signed with its own certificate, not one issued by
  Apple, so Homebrew clears the download mark that would otherwise block the first start.
- UDSpace has no Dock icon. It shows the active workspace in the menu bar; see
  [Menu-bar icon](../menu-bar/).

## Recommended macOS settings

A few settings of macOS make it work better with UDSpace. Run this once:

```sh
defaults write com.apple.universalaccess reduceMotion -bool true
defaults write com.apple.Accessibility ReduceMotionEnabled -bool true
defaults write com.apple.dock expose-group-apps -bool true
defaults write com.apple.dock autohide -bool true
defaults write com.apple.dock tilesize -int 16
killall Dock
```

| Setting | What you get |
| --- | --- |
| Reduce motion (the first two lines) | No sliding desktop when you switch to or from a window in the full screen of macOS: the screen changes with a short fade. |
| `expose-group-apps` | Mission Control shows the windows of workspaces that are not shown at a readable size, grouped by application, and not as tiny thumbnails in a corner. |
| `autohide`, `tilesize` | The Dock hides until the pointer reaches its edge, so the tiles get its room, and it is as small as macOS allows when it shows. |

The same switches are in System Settings: **Accessibility → Display → Reduce motion** and
**Desktop & Dock → Mission Control → Group windows by application**, and the Dock's size and
**Automatically hide and show the Dock** in **Desktop & Dock**. To undo:

```sh
defaults delete com.apple.universalaccess reduceMotion
defaults delete com.apple.Accessibility ReduceMotionEnabled
defaults delete com.apple.dock expose-group-apps
defaults delete com.apple.dock autohide
defaults delete com.apple.dock tilesize
killall Dock
```

## Stop UDSpace

Choose **Quit UDSpace** in the menu of the menu-bar icon, or run:

```sh
pkill -x udspace
```

UDSpace first brings back every window it had put out of sight, then ends. Uninstalling or
updating through Homebrew does the same, and so does UDSpace itself when a part of it fails.

Only a forced end leaves windows out of sight: `kill -9`, or the computer losing power. Start
UDSpace again and it takes those windows back into the layout.

## Ubuntu (.deb)

Each release has a `.deb` package for Ubuntu 24.04 and 26.04, for x86_64 (`amd64`) and ARM
(`arm64`), on the [releases page](https://github.com/VasylHerman/UDSpace/releases). Download the
one for your machine (`dpkg --print-architecture` tells which) and install it:

```sh
sudo apt install ./udspace_<version>_"$(dpkg --print-architecture)".deb
```

The package installs two parts for every user of the machine: the `udspace` command in
`/usr/bin`, and the GNOME Shell extension in
`/usr/share/gnome-shell/extensions/udspace@vasylherman.github.io`. It installs no service:
UDSpace starts itself at login only when you ask for that in the config.

1. Log out and log in again, so that GNOME Shell finds the new extension.
2. Enable the extension:

   ```sh
   gnome-extensions enable udspace@vasylherman.github.io
   ```

3. Start UDSpace once with `udspace &`. With `start-at-login = true` in the config, the running
   UDSpace writes and enables a systemd user service of its own, and from then on it starts
   with each login.

[Linux](../linux/#set-it-up) goes on from here to a config of your own, and lists the
[supported versions](../linux/#supported-versions).

To update, install the package of the new version the same way.

## Download

Every version is on the [releases page](https://github.com/VasylHerman/UDSpace/releases), with a
checksum file next to each archive.

## From source

You need [mise](https://mise.jdx.dev), which installs the pinned Rust toolchain for you.

```sh
git clone https://github.com/VasylHerman/UDSpace
cd udspace
mise install
mise run build
```

The binary is written to `target/release/udspace`. `mise run dist` builds the signed
`UDSpace.app`; see [Development](../development/) for the signing setup.

## Uninstall

On macOS:

```sh
brew uninstall --cask udspace
```

On Ubuntu, if you set `start-at-login = true`, first set it to `false` while UDSpace runs:
UDSpace then disables and removes the user service it wrote in `~/.config/systemd/user`. The
package does not know about that service, and removing the package leaves it behind. Then:

```sh
sudo apt remove udspace
```

This removes the `udspace` command and the extension. Log out and in to unload the extension
from GNOME Shell.
