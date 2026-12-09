---
title: "5. Sizes are proportions and layout is a pure function"
---

**Status:** Accepted · 2026-12-09

## Context

Storing pixel sizes in the tree ties the layout to one monitor resolution and forces the layout pass to rewrite the tree to keep sizes consistent.

## Decision

Each child of a container stores its share as a fraction of the container. Layout is a pure function from (tree, monitor rectangle, gaps) to a list of window rectangles. It never mutates the tree.

## Consequences

- A layout survives a resolution change, moving to another monitor, and being saved and restored.
- `resize` commands in pixels are converted to a change of fraction at the time they run.
- Layout is trivially testable with golden rectangles.
