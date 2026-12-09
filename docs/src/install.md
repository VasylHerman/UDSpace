# Install

> UDSpace is in early development. What installs today is the `udspace` command-line binary; the
> window manager itself is not implemented yet. See [Status and roadmap](roadmap.md).

## Homebrew (macOS)

```sh
brew install vasylherman/tap/udspace
```

This installs a universal binary (Apple silicon and Intel). To update:

```sh
brew upgrade udspace
```

Check what you have:

```sh
udspace --version
udspace --config-path
```

Once the window manager lands, you will also grant UDSpace the **Accessibility** permission
(System Settings → Privacy & Security → Accessibility).

## Download

Every version is on the [releases page](https://github.com/vasylherman/udspace/releases), with a
checksum file next to each archive.

## From source

You need [mise](https://mise.jdx.dev), which installs the pinned Rust toolchain for you.

```sh
git clone https://github.com/vasylherman/udspace
cd udspace
mise install
mise run build
```

The binary is written to `target/release/udspace`.

## Uninstall

```sh
brew uninstall udspace
```
