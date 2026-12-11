# UDSpace

A keyboard-driven tiling window manager written in Rust, for macOS and Ubuntu Desktop.

> **Status: version 1 for macOS is released.** Tiling, workspaces, several monitors, window rules,
> key bindings and the pointer work. On Ubuntu Desktop 24.04 and 26.04 (GNOME on Wayland) the same
> works through a GNOME Shell extension; it has been checked in virtual machines, not yet on a real
> desktop. See [Linux](https://vasylherman.github.io/UDSpace/linux/).

- **Docs:** https://vasylherman.github.io/UDSpace/
- **Getting started:** https://vasylherman.github.io/UDSpace/getting-started/
- **Roadmap:** https://vasylherman.github.io/UDSpace/roadmap/

## Install

On macOS:

```sh
brew install --cask vasylherman/tap/udspace
open -a UDSpace
```

On Ubuntu, install the `.deb` package of the
[latest release](https://github.com/VasylHerman/UDSpace/releases) and follow
[Linux](https://vasylherman.github.io/UDSpace/linux/#set-it-up).

## Build from source

```sh
mise install
mise run ci
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
