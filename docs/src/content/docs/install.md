---
title: "Install"
---

:::caution
UDSpace is in early development. It tiles your windows and applies your window rules, but it has
no keyboard shortcuts yet. Until then you control it from a terminal, for example
`udspace workspace 2`; see [Command line](../cli/) and [Status and roadmap](../roadmap/).
:::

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
- UDSpace has no Dock icon and no menu bar item.

## Stop UDSpace

```sh
pkill -x udspace
```

UDSpace first brings back every window it had put out of sight, then ends. Uninstalling or
updating through Homebrew does the same.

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

```sh
brew uninstall --cask udspace
```
