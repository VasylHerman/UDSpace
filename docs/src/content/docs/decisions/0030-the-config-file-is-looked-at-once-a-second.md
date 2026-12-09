---
title: "30. The config file is looked at once a second"
---

**Status:** Accepted · 2026-12-09

## Context

An edit of the config file should apply without a restart. The file is often a symbolic link into a dotfiles repository, and editors save in different ways: some write the file in place, some write a new file and rename it over the old one. A watcher that follows one file misses the second way; one that follows the directory misses a change behind a link.

## Decision

- Once a second UDSpace reads when the file was last written and how long it is, following links. When either differs from the last look, or the file appeared or disappeared, it runs `reload-config`.
- No file-watching dependency and no interface of the operating system for it.

## Consequences

- Every way of saving and every arrangement of links works the same way, on macOS and later on Linux.
- A change applies up to a second after the save.
- One cheap question to the file system every second, for as long as UDSpace runs.
- Two saves within the same second that leave the same length and time stamp would be missed; file systems that UDSpace runs on keep time finer than that.
