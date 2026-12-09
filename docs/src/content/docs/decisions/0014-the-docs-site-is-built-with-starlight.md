---
title: "14. The docs site is built with Starlight"
---

**Status:** Accepted · 2026-12-09

## Context

The docs must look good enough to be the public face of the project, and they exist in more than one language. The first site builder produced plain pages and had no support for languages, so the second language was a separate site joined by a hand-made switch.

## Decision

The docs site is built with Starlight. Pages stay plain Markdown files in `docs/src/content/docs/`, with one folder per translated language. Node.js is pinned in `mise.toml` and is used only to build the docs.

## Consequences

- The language picker, per-language search and the English fallback for untranslated pages come from the site builder, not from our own code.
- Pages can use cards, tabs and callouts, and the site has a landing page.
- Building the docs needs Node.js and downloaded packages; their exact versions are locked in `docs/package-lock.json`.
- The user-guide content must still be kept in step by hand; `mise run docs:check` guards its structure.
