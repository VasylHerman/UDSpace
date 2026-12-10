---
title: "39. Platform tables are laid over the shared config"
---

**Status:** Accepted · 2026-12-10

## Context

A user with a Mac and a Linux machine wants one config file. Most of it is the same on both:
gaps, workspaces, most bindings. Some of it differs: a binding that the desktop of one platform
holds, a setting that exists only for macOS, and the identifiers of applications, which are
different on each platform.

## Decision

- `if.app-id` compares with the identifier the backend reports: the bundle identifier on macOS,
  the application identifier or, without one, the window class on Linux. Nothing checks that an
  identifier exists, so a rule for the other platform loads and never matches.
- Optional tables `[platform.macos]` and `[platform.linux]` take every key of the top of the file
  except `config-version`. The table of the running platform is laid over the shared settings:
  a value replaces the shared one, a binding replaces the one with the same key combination in
  its mode, a rule is added after the shared rules, and a gap or a workspace pin replaces only
  what it names.
- The core stays pure: `Config::parse_for` takes the platform as an argument, and
  `Config::parse` passes the platform of the build, known when it is compiled.
- Both tables are checked on every platform, each laid over the shared settings, so
  `--check-config` on one machine finds the mistakes of the other. A `mode` command in a platform
  table must name a mode of that platform; one at the top of the file must name a mode that
  exists on every platform, so a file that loads on one machine also loads on the other.
- Laying a platform table over keeps the order of the shared bindings, modes and workspace pins:
  an entry it replaces stays where it stands, and a new one comes after the shared ones. The
  macOS menu shows the first binding that switches to a workspace, so the order matters.
- `udspace focused-app-id` prints the identifier of the focused window exactly as `if.app-id`
  compares it.

## Consequences

- A platform table only adds and replaces: it cannot remove a shared binding or rule. A binding
  that one platform must not have belongs in the table of the other platform instead.
- Rules of a platform table run after all shared rules, so a shared rule that stops the checking
  wins over them.
