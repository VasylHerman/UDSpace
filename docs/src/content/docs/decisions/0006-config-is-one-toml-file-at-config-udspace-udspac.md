---
title: "6. Config is one TOML file at ~/.config/udspace/udspace.toml"
---

**Status:** Accepted · 2026-12-09

## Context

Users keep window-manager config in dotfiles and often symlink it. Config mistakes must be easy to fix.

## Decision

UDSpace reads `$XDG_CONFIG_HOME/udspace/udspace.toml`, falling back to `~/.config/udspace/udspace.toml`, on every platform. The format is TOML, `config-version = 2`. Parsing collects every problem and reports each with its location in the file. Unknown keys are errors. A config with errors is not applied: the previous good config stays active.

## Consequences

- The file may be a symlink; the watcher follows it.
- A broken edit never leaves the user without key bindings.
- The format is documented key by key in the [configuration page](https://vasylherman.github.io/UDSpace/configuration.html).
