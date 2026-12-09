---
title: "12. Mise tasks are the build system; docs are published to GitHub Pages"
---

**Status:** Accepted · 2026-12-09

## Context

The project needs reproducible builds and a docs site from the first commit, without depending on a CI service yet.

## Decision

Tool versions are pinned in `mise.toml`. Every build, test, lint, audit, docs and release step is a plain script in `mise/tasks/`. `mise run ci` is the definition of a passing change. Docs are a static site in `docs/`, built as [decision 14](../0014-the-docs-site-is-built-with-starlight/) describes and published to the `gh-pages` branch by `mise run docs:deploy`.

## Consequences

- Any CI system can be added later by calling the same scripts.
- User and developer docs are updated in the same change as the feature, and republished at the end of each iteration.
- Work is planned in GitHub issues. Decisions are recorded here, in the docs, and change in the same commit as the code that follows them.
