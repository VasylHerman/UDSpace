---
title: "1. The core is pure and has one owner of state"
---

**Status:** Accepted · 2026-12-09

## Context

A window manager reacts to many asynchronous sources at once: key presses, new windows, monitor changes, commands. If handlers can interleave half-way through an update, the window tree ends up in states nobody designed, and those bugs are hard to reproduce.

## Decision

`udspace-core` is a state machine. It receives one event at a time and returns the new state plus a list of effects for the backend to apply. It performs no I/O, starts no threads and has no global variables. One thread owns the state.

## Consequences

- Every rule of the window manager is unit-tested without a display or an operating system.
- An event is always handled to completion before the next one starts.
- Backends are thin: they translate OS notifications into events and effects into OS calls.
- Anything that needs to wait on the OS is expressed as an effect followed by a later event, not as a blocking call in the core.
