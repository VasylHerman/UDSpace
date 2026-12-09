# UDSpace

A keyboard-driven tiling window manager in Rust. macOS is the v1 target; Linux comes later.

## Commands

All tools are pinned in `mise.toml`. Run `mise install` once.

- `mise run ci` - everything that must pass before a change is done: lint, test, audit, build, docs.
- `mise run test` - tests only (`cargo nextest`, then doctests).
- `mise run lint` / `mise run fmt` - clippy with warnings as errors, rustfmt.
- `mise run docs:serve` - preview the docs; `mise run docs:deploy` publishes them to GitHub Pages.

## Architecture rules

- `crates/udspace-core` is pure: no OS calls, no threads, no I/O, no global state. It takes an
  event and returns the new state plus effects. Everything in it is unit-tested.
- Platform code lives behind a backend trait in its own crate. `unsafe` is denied workspace-wide;
  a backend crate that needs FFI allows it locally and documents every `unsafe` block.
- One thread owns all window-manager state. Never share mutable state between threads.
- Sizes in the tree are proportions, not pixels.
- A broken invariant is repaired and logged, never a panic.

## Planning

- Work is planned in GitHub issues with milestones; the pinned "v1 plan" issue is the index. Start
  a change from its issue and close the issue when its "Done when" list is met. Keep issues current:
  re-scope or add issues as the plan changes.
- Architecture and technical decisions are pages in `docs/src/decisions/`, added or edited in the
  same commit as the code that depends on them. Open questions are issues labelled `open-question`.

## Docs

- `docs/` is the public site. Update the matching page and `docs/src/roadmap.md` in the same change
  that adds or changes a feature. Republish with `mise run docs:deploy` at the end of each iteration.
- Describe UDSpace on its own terms. Do not name or compare it with other window managers anywhere
  in the repository: code, comments, docs, commit messages or error text.

## Conventions

- Rust edition 2024. Public items have doc comments.
- Add a dependency only when it removes real work, and run `mise run audit` after adding it.
