# Install

> Nothing is published yet. This page describes how installation will work for v1.

## Homebrew (macOS)

```sh
brew install vasylherman/tap/udspace
```

Then start UDSpace and grant it the **Accessibility** permission when macOS asks
(System Settings → Privacy & Security → Accessibility).

## From source

You need [mise](https://mise.jdx.dev), which installs the pinned Rust toolchain for you.

```sh
git clone https://github.com/vasylherman/udspace
cd udspace
mise install
mise run build
```

The binary is written to `target/release/udspace`.
