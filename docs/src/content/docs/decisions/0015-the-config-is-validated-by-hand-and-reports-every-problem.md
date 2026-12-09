---
title: "15. The config is validated by hand and reports every problem"
---

**Status:** Accepted · 2026-12-09

## Context

A config file with a mistake must not leave the user guessing. Deserializing straight into typed structures stops at the first problem and often loses its place in the file.

## Decision

The `toml` crate parses the text into a tree in which every key and value keeps its position. The core then walks that tree by hand, key by key, into the typed `Config`. Each problem becomes an error with a kind, a message, and a line and column. All problems are collected and returned together, in file order.

- An unknown key or a value of the wrong type is an error, never ignored.
- When the file is not valid TOML, only the syntax problems are reported.
- A config with errors is never applied: `Config::reload` leaves the active config untouched.
- The config used when no file exists is a TOML text built into the binary and read by the same parser.
- Key combinations and commands are read while the config is parsed, so a mistake in either is located like any other problem. A key combination bound twice in a mode, or a `mode` command that names an undefined mode, is an error.

## Consequences

- Adding a setting means adding one arm to the parser and one test for its error, not a derive.
- Tables are read sorted by key, so bindings and pinned workspaces do not keep file order. Nothing depends on that order; lists such as window rules do keep it.
- `udspace --check-config` gives users and editors the same messages the running window manager logs.
