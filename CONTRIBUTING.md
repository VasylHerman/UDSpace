# Contributing to UDSpace

Thank you for helping. UDSpace is in early development, so the most useful contributions right now
are bug reports, and fixes for issues that are already open.

## Before you write code

- Look for an existing [issue](https://github.com/VasylHerman/UDSpace/issues). The pinned
  **v1 plan** issue shows what is planned and in what order.
- For anything larger than a small fix, open an issue first and describe what you want to change.
  It saves you from writing something that does not fit the design.
- The design and the reasons behind it are in the docs:
  [Design](https://vasylherman.github.io/UDSpace/design.html) and
  [Decisions](https://vasylherman.github.io/UDSpace/decisions.html).

## Making a change

1. Install [mise](https://mise.jdx.dev) and run `mise install`. It installs the pinned toolchain.
2. Create a branch and make your change, with tests.
3. Update the docs in `docs/src/content/docs/` in the same change if behaviour, config or commands change.
4. Run `mise run ci`. It must pass: formatting, lints, tests, dependency audit, build, docs build.
5. Open a pull request. Say which issue it closes (`Closes #123`).

The full developer guide is at
[Development](https://vasylherman.github.io/UDSpace/development.html).

## What to expect

- This repository has no hosted CI yet. A maintainer checks out your pull request and runs
  `mise run ci` on it locally before merging, so a pull request that passes on your machine is the
  fastest one to merge.
- Pull requests are squash-merged. The title becomes a line in the release notes, so write it for
  users: `fix(core): keep focus on the same window after a resize`.
- Commit subjects use the form `type(scope): subject`, lowercase, imperative, no trailing period.

## Reporting a bug

Include the UDSpace version (`udspace --version`), your operating system version, what you did,
what you expected and what happened.

## License

By contributing you agree that your contribution is licensed under the [MIT License](LICENSE).
