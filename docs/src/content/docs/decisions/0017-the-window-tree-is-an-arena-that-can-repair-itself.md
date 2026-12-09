---
title: "17. The window tree is an arena that can repair itself"
---

**Status:** Accepted · 2026-12-09

## Context

The tree is changed by every command and every window event, and other parts of the core hold references into it: the focused window, the previous workspace, a window being dragged. Nodes that own each other through pointers make such references either unsafe or awkward, and a single mistake can leave the structure in a state the code never expected.

## Decision

All nodes live in one arena. A node is named by a handle that holds its slot and a generation number; freeing a node raises the generation, so a handle kept too long stops resolving instead of pointing at whatever reused the slot.

- Each workspace has one tiling root, which is always a container, and four sets of windows that are not tiled.
- A container keeps its children twice: in layout order and in most-recently-used order.
- A child's size is a weight relative to its siblings. A new child gets the mean weight of its siblings.
- Operations refuse what would break the structure and leave the tree unchanged. They do not tidy it; normalization is a separate step that the caller runs after a change.
- `check` lists any damage and `repair` fixes it, keeping every window it can still find. Every walk over the tree is bounded by the number of nodes, so even a damaged tree cannot hang the window manager.

## Consequences

- Other state refers to nodes by handle and must expect a handle to be dead.
- Random-operation tests assert after every step that the tree is sound, and that normalizing twice equals normalizing once. They use a small seeded generator in the test itself: a failure prints its seed and the operations that led to it, and no test dependency is needed.
- Damage can only be made by hand in tests inside the module, which is also where the repair is tested.
