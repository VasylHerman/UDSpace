---
title: "Install"
---

:::caution
UDSpace is in early development. What installs today is the `udspace` command-line binary; the
window manager itself is not implemented yet. See [Status and roadmap](../roadmap/).
:::

## Homebrew (macOS)

```sh
brew install --cask vasylherman/tap/udspace
```

This installs a prebuilt universal binary (Apple silicon and Intel). Nothing is compiled, so it
does not need Xcode or the Command Line Tools. To update:

```sh
brew upgrade --cask udspace
```

Check what you have:

```sh
udspace --version
udspace --config-path
```

Once the window manager lands, you will also grant UDSpace the **Accessibility** permission
(System Settings → Privacy & Security → Accessibility).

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

The binary is written to `target/release/udspace`.

## Uninstall

```sh
brew uninstall --cask udspace
```
