---
title: "44. The start page is a product page outside the docs layout"
---

**Status:** Accepted · 2026-12-11

## Context

The start page of the site said what UDSpace does in text and cards. A visitor could not see it work
without installing it. Fitting a demo into the docs layout kept its tall title area, sidebar-width
content and docs styles, and the install commands and the demo ended up below the first screen.

## Decision

- The start page, in English and in Ukrainian, is an Astro page of its own (`docs/src/pages/`) with
  its own layout (`docs/src/layouts/Home.astro`). Every other page stays in the docs layout.
- The page is dark, with the orange accent of UDSpace. The shared components (install box, demo,
  cards) read the docs colour variables, and the start layout sets them to the same dark look.
- The demo is a Mac desktop with UDSpace running: the workspaces of a daily config, a keyboard that
  works with the real keys, and the four "things to try" cards play their keys in it. It stands
  still until the visitor acts.
- The install box sits on the New Tab page of the browser in workspace 1, so switching workspaces
  shows what UDSpace does with it. On a phone it stands above the demo instead.
- The editor in workspace 2 shows `docs/public/preset.toml`, read when the site is built.
- Workspace 3 plays the UDSpace film from YouTube, loaded only while that workspace is shown.
- The version comes from `Cargo.toml` when the site is built; the page needs no network to build.

## Consequences

- A visitor can try every main feature in the browser before installing.
- The start page does not follow docs-layout changes on its own; its header, footer and colours
  are kept in `Home.astro`.
- Nothing from YouTube loads until workspace 3 is shown.
