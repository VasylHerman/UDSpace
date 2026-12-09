---
title: "Development"
---

All tools are pinned and run through [mise](https://mise.jdx.dev).

```sh
mise install        # install the Rust toolchain, test runner, audit tool and Node.js
mise tasks          # list every task
```

| Task | What it does |
| --- | --- |
| `mise run build` | Build all crates in release mode. |
| `mise run test` | Run all tests. |
| `mise run test:linux` | Lint and test the core in a Linux container. |
| `mise run sign:setup` | Create the certificate macOS builds are signed with, once per machine. |
| `mise run lint` | Check formatting and run clippy with warnings as errors. |
| `mise run fmt` | Format all Rust code. |
| `mise run audit` | Check dependencies for security advisories, banned licenses and unknown sources. |
| `mise run ci` | Everything a CI run must pass: lint, test, audit, release build, docs build. |
| `mise run docs:build` | Build this site, all languages, into `docs/dist`, and check its links. |
| `mise run docs:check` | Check that each translated page matches the English page in structure. |
| `mise run docs:links` | Check that every link inside the built site leads to a page. |
| `mise run docs:serve` | Serve this site locally with live reload. |
| `mise run docs:deploy` | Build this site and publish it to the `gh-pages` branch. |
| `mise run start <issue>` | Start an iteration: create the branch for an issue. |
| `mise run ship` | Run `ci`, open a pull request that closes the issue, squash-merge it. |
| `mise run dist` | Build, sign and package the universal `UDSpace.app` into `target/dist`. |
| `mise run release [patch\|minor\|major]` | Bump the version, tag, publish a GitHub release. |
| `mise run brew:update` | Point the Homebrew cask at the release of the current version. |
| `mise run brew:cask <version> <sha256>` | Print the cask for a version, for testing it before a release. |
| `mise run pr:check <number>` | Check someone else's pull request locally in a separate checkout. |
| `mise run cicd [patch\|minor\|major]` | Finish an iteration: `ship`, `release`, `docs:deploy`, `brew:update`. |

Tasks are plain scripts in `mise/tasks/`, so any CI system can call them directly.

## An iteration, start to finish

Every change follows the same path.

```sh
mise run start 15        # branch 15-config-parser-... from an up-to-date main
# ... write code, tests and docs; commit ...
mise run cicd            # or: mise run cicd minor
```

`mise run cicd` does, in order, and stops at the first failure:

1. **ship**: runs `mise run ci`, pushes the branch, opens a pull request that closes the issue, and
   squash-merges it into `main`.
2. **release**: bumps the version (patch by default), runs `ci` again on `main`, tags `vX.Y.Z`,
   builds the macOS universal binary and publishes a GitHub release with it.
3. **docs:deploy**: republishes this site.
4. **brew:update**: points the Homebrew cask at the new release.

Each step is also a task of its own, and each refuses to run from the wrong state (uncommitted
changes, wrong branch, nothing to release) before changing anything.

### Pull requests from other people

There is no hosted CI, so a pull request is checked on a maintainer's machine:

```sh
gh pr diff 123           # read it first
mise run pr:check 123    # checks it out separately, lists what changed, asks, then runs ci
gh pr merge 123 --squash # if it passes
mise run cicd            # on main: release, docs, Homebrew
```

Checking a pull request builds and runs its code on your machine. `pr:check` lists the changed
files, points out any that execute during a build or a task (build scripts, manifests, task
scripts), and asks before running anything. Read the diff before you answer yes.

### Versions and release notes

- A release is named after its tag, `vX.Y.Z`.
- Versions follow `MAJOR.MINOR.PATCH`. Before 1.0, an iteration is a patch release, and a minor
  release marks a finished milestone.
- There is no hand-written changelog file. The
  [GitHub releases](https://github.com/VasylHerman/UDSpace/releases) are the changelog: each
  release lists the pull requests merged since the previous one, grouped by label
  (`.github/release.yml`). A pull request takes its title from the commit and its labels from the
  issue, so a good issue and a good commit subject make a good changelog entry.

### Signing

Release binaries carry an ad-hoc signature. Set `UDSPACE_SIGN_IDENTITY` to a certificate name to
sign with it instead.

## The docs site

The site is built with [Starlight](https://starlight.astro.build). Node.js is pinned in `mise.toml`
and is needed only for the docs, never for UDSpace itself.

- Pages are Markdown files in `docs/src/content/docs/`. The file path is the page address.
- The sidebar, languages and colours are set in `docs/astro.config.mjs` and
  `docs/src/styles/custom.css`.
- A page named `.mdx` can use components such as cards and tabs; a `:::note` or `:::caution` block
  in any page becomes a callout.
- Plain-text copies of the English pages for AI agents are generated at build time:
  [`llms.txt`](https://vasylherman.github.io/UDSpace/llms.txt) (index), `llms-full.txt` (every
  page) and `llms-small.txt` (shortened).
- Link to another page with a relative address that ends in a slash, such as `../install/`.
  `mise run docs:links` fails the build when a link inside the site leads nowhere.

## Translations

English is the default language and the source for every page. The user guide is also published
in Ukrainian. A page that has no translation is shown in English inside the Ukrainian site, with a
notice.

| Language | Sources | Published at |
| --- | --- | --- |
| English | `docs/src/content/docs/` | `/UDSpace/` |
| Ukrainian | `docs/src/content/docs/uk/` | `/UDSpace/uk/` |

- A change to a user-guide page updates the same page in every language in the same commit.
- `mise run docs:check` runs as part of `docs:build` and `ci`. It fails when a user-guide page is
  missing in a translation, or when the two versions differ in the number of headings, code blocks,
  table rows or callouts. It cannot judge wording, so read the translation when you change a
  sentence.
- Commands, config keys and code blocks are never translated.
- To add a language, add it to `locales` in `docs/astro.config.mjs` and to `languages` in
  `mise/tasks/docs/check`, then translate the user guide into `docs/src/content/docs/<code>/`.

## Signing the macOS app

macOS ties the Accessibility permission to the bundle identifier and the certificate an
application is signed with. A build signed with another certificate, or with none, is a
different application to macOS and has to be approved again.

```sh
mise run sign:setup   # once per machine
mise run dist         # builds and signs target/dist/.../UDSpace.app
```

- `sign:setup` creates a self-signed code-signing certificate named `UDSpace Self-Signed`, valid
  for ten years, in a keychain of its own (`~/Library/Keychains/udspace-signing.keychain-db`).
  The password of that keychain is stored in your login keychain. Signing therefore never shows
  a dialog and never needs your login password.
- `dist` signs with that certificate. Set `UDSPACE_SIGN_IDENTITY` to sign with another identity,
  for example a Developer ID.
- Without a certificate, `dist` signs ad hoc and warns: such a build loses the permission on
  every rebuild.
- Releases must be made on the machine that holds the certificate. To release from another
  machine, copy the keychain file and its password there; a new certificate would make every
  user approve UDSpace again.
- The bundle identifier, the minimum macOS version and the certificate name are set in
  `mise/lib/common.sh`.

## Checking the macOS backend on a test machine

The binary has no testing or probing options. A running UDSpace is checked from outside, over
SSH, with tools macOS already has:

| Need | Tool |
|---|---|
| Start and stop UDSpace, open applications | `open`, `pkill` |
| Read where every window is | `osascript` with System Events |
| Press keys | `osascript` with System Events |
| Move, click and drag the pointer | `cliclick` |
| Rearrange the monitors, or mirror them to stand in for unplugging one | `displayplacer` |
| See the result | `screencapture` |

- The first `osascript` call that uses System Events asks once, on the screen of the test
  machine, whether the SSH process may control it.
- The logic is tested without a machine: the core through the simulated backend, the pure parts
  of the macOS backend through unit tests.

## The Homebrew cask

`mise run cicd` writes the cask for the new version into the tap. Before it pushes, it lets
Homebrew read the cask from the local copy of the tap and stops when Homebrew reports an error or
a warning. For that check the tap must be installed on the release machine:

```sh
brew tap vasylherman/tap
```

## The Linux check

The core must not depend on macOS, long before a Linux backend exists. `mise run test:linux` runs
clippy and the tests of `udspace-core` inside a Linux container with the same Rust version as the
host. It is part of `mise run ci`.

- It needs a running container runtime that provides the `docker` command. Without one the check
  is skipped with a message, and `ci` goes on.
- The source is mounted read-only. Build output is kept in container volumes
  (`udspace-linux-target`, `udspace-linux-cargo`), so only the first run is slow.

## Writing a scenario test

A scenario test drives the whole core through a simulated backend: fake monitors and windows
that obey the effects. It reads like a session.

```rust
use udspace_core::sim::Sim;

#[test]
fn when_a_window_is_moved_left_then_frames_follow() {
    let mut sim = Sim::single("[mode.main.binding]\nalt-shift-h = 'move left'\n");
    sim.open("a");
    sim.open("b");

    sim.press("alt-shift-h");

    assert_eq!(sim.frames(), "a 600,0 600x900\nb 0,0 600x900\n");
}
```

- `Sim::single(config)` gives one monitor of 1200 by 900; `Sim::new(config, monitors)` any set.
- Act with `open`, `open_dialog`, `close`, `click`, `drag`, `press`, `command`, `connect` and
  `load_config`, or `send` any event.
- Look with `frames`, `hidden`, `focused`, `workspaces`, `tree`, `hotkeys`, `pointer`,
  `messages` and `take_effects`.
- `press` fails the test when the key is not bound in the active mode, as the real system would
  not deliver it.

Scenario tests live in `crates/udspace-core/tests/scenario.rs`. Tests of one command on one tree
use the one-line tree notation in `tests/support`, for example `h[a v[b c]]`.

## Layout of the repository

| Path | Contents |
| --- | --- |
| `crates/udspace-core` | Platform-neutral core: config, window tree, layout, commands, the engine and a simulated backend. |
| `crates/udspace-macos` | The macOS backend: the only crate that calls macOS and uses `unsafe`. |
| `crates/udspace` | The `udspace` binary. |
| `packaging` | The `Info.plist` template of the app bundle. |
| `docs` | This site: pages in `docs/src/content/docs`, translations in a folder per language. |
| `mise/tasks` | Build, test and release scripts. |
| `mise/lib` | Helpers shared by the task scripts. |
| `.github/release.yml` | How generated release notes are grouped. |

## How we work

- **An iteration starts from an issue and ends with a release.** See
  [An iteration, start to finish](#an-iteration-start-to-finish).
- **Work is planned in issues.** Every change belongs to an
  [issue](https://github.com/VasylHerman/UDSpace/issues), grouped into milestones. An issue is
  closed by the change that meets its "Done when" list. The pinned **v1 plan** issue is the index.
- **Decisions are recorded in these docs.** See [Decisions](../decisions/). An open question is an
  issue labelled `open-question` until it is settled.
- **Docs move with the code.** The user guide, these developer pages and the
  [roadmap](../roadmap/) are updated in the same change as the feature, and the site is republished
  by `mise run cicd` at the end of each iteration.
