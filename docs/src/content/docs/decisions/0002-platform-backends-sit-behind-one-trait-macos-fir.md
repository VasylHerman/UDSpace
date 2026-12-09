---
title: "2. Platform backends sit behind one trait; macOS first"
---

**Status:** Accepted · 2026-12-09

## Context

UDSpace targets macOS and Linux. The two systems give a window manager completely different powers, but the tree, layout, commands and config are the same.

## Decision

All platform code lives in a backend crate that implements one trait: deliver events to the core, apply effects from it. v1 ships the macOS backend only. The core must compile and pass its tests on Linux from day one.

## Consequences

- No `cfg(target_os)` in `udspace-core`.
- A simulated backend exists for tests and is the reference implementation of the trait.
- Linux is added as a new crate, not a rewrite.
