---
title: "8. One binary, one process, a Unix socket for the CLI"
---

**Status:** Accepted · 2026-12-09

## Context

UDSpace needs a long-running process, a menu-bar icon and a way to send it commands from a shell.

## Decision

There is one binary, `udspace`. Run with no subcommand it is the window manager, including the menu-bar icon. Run with a command (`udspace focus left`) it is a client: it sends the command over a Unix socket to the running instance and prints the result. The wire format is versioned JSON, one request and one response per line.

## Consequences

- Homebrew installs a single executable.
- The same command parser serves key bindings, window rules and the CLI.
- The socket lives in a per-user directory with owner-only permissions.
