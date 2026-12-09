# Development

All tools are pinned and run through [mise](https://mise.jdx.dev).

```sh
mise install        # install the Rust toolchain, test runner, audit tool and mdBook
mise tasks          # list every task
```

| Task | What it does |
| --- | --- |
| `mise run build` | Build all crates in release mode. |
| `mise run test` | Run all tests. |
| `mise run lint` | Check formatting and run clippy with warnings as errors. |
| `mise run fmt` | Format all Rust code. |
| `mise run audit` | Check dependencies for security advisories, banned licenses and unknown sources. |
| `mise run ci` | Everything a CI run must pass: lint, test, audit, release build, docs build. |
| `mise run docs:build` | Build this site into `docs/book`. |
| `mise run docs:serve` | Serve this site locally with live reload. |
| `mise run docs:deploy` | Build this site and publish it to the `gh-pages` branch. |

Tasks are plain scripts in `mise/tasks/`, so any CI system can call them directly.

## Layout of the repository

| Path | Contents |
| --- | --- |
| `crates/udspace-core` | Platform-neutral core: config, window tree, layout, commands. |
| `crates/udspace` | The `udspace` binary. |
| `docs` | This site (mdBook). |
| `mise/tasks` | Build, test and release scripts. |

## How we work

- **Work is planned in issues.** Every change belongs to an
  [issue](https://github.com/vasylherman/udspace/issues), grouped into milestones. An issue is
  closed by the change that meets its "Done when" list. The pinned **v1 plan** issue is the index.
- **Decisions are recorded in these docs.** See [Decisions](decisions.md). An open question is an
  issue labelled `open-question` until it is settled.
- **Docs move with the code.** The user guide, these developer pages and the
  [roadmap](roadmap.md) are updated in the same change as the feature, and the site is republished
  with `mise run docs:deploy` at the end of each iteration.
