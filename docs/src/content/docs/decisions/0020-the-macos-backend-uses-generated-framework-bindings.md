---
title: "20. The macOS backend uses generated framework bindings"
---

**Status:** Accepted · 2026-12-09

## Context

Window management on macOS goes through system frameworks: AppKit for the application itself, the Accessibility API to read and move windows, CoreGraphics for displays and keys. Rust has to call them somehow.

## Decision

The backend uses the `objc2` family of crates: `objc2`, `objc2-foundation`, `objc2-app-kit`, `objc2-application-services`, `objc2-core-foundation` and `block2`. They are generated from the system headers.

- Each crate is added with default features off and only the features the code uses.
- They are dependencies of `udspace-macos` only, and only when building for macOS.
- `unsafe` stays denied across the workspace. `udspace-macos` allows it, and every `unsafe` block states why it is sound.
- UDSpace supports the current major version of macOS and the one before it. The minimum is set in one place and written into the app bundle.

## Consequences

- Most calls are safe functions with checked types; hand-written declarations are the exception.
- The choice can be reversed at limited cost: the core exchanges only events and effects with a backend, so other bindings would change this one crate.
- The core is linted and tested on Linux in every `ci` run, which proves none of this leaks into it.
