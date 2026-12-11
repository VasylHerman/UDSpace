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
| `mise run test:linux` | Lint and test the core, the Linux backend and the `udspace` command in a Linux container. |
| `mise run sign:setup` | Create the certificate macOS builds are signed with, once per machine. |
| `mise run lint` | Check formatting and run clippy with warnings as errors. |
| `mise run fmt` | Format all Rust code. |
| `mise run audit` | Check dependencies for security advisories, banned licenses and unknown sources. |
| `mise run ci` | Everything a CI run must pass: lint, test, audit, release build, docs build, extension checks. |
| `mise run ext:lint` | Type-check the GNOME Shell extension and check that it never makes a call that waits. |
| `mise run ext:test` | Run the tests of the extension's pure modules with Node.js. |
| `mise run ext:pack` | Pack the extension into `target/extension/`. |
| `mise run ext:install [release]` | Install the packed extension here on GNOME, or in the virtual machine of `ext:session`. |
| `mise run ext:session [release]` | Start a headless GNOME session with two monitors and the extension in a virtual machine. |
| `mise run ext:cycle [count] [release]` | Disable and enable the extension in that session and check the shell log stays clean. |
| `mise run test:e2e [release]` | Install the `.deb` in that virtual machine and run the end-to-end scenarios on GNOME; not part of `ci`. |
| `mise run docs:build` | Build this site, all languages, into `docs/dist`, and check its links. |
| `mise run docs:check` | Check that each translated page matches the English page in structure. |
| `mise run docs:links` | Check that every link inside the built site leads to a page. |
| `mise run docs:serve` | Serve this site locally with live reload. |
| `mise run docs:deploy` | Build this site and publish it to the `gh-pages` branch. |
| `mise run start <issue>` | Start an iteration: create the branch for an issue. |
| `mise run ship` | Run `ci`, open a pull request that closes the issue, squash-merge it. |
| `mise run dist` | Build, sign and package the universal `UDSpace.app` into `target/dist`. |
| `mise run release` | Tag the merged version and publish a GitHub release with the macOS app and the `.deb` packages. |
| `mise run release:deb` | Build the `.deb` packages for Ubuntu, `amd64` and `arm64`, into `target/deb`, in a Linux container. |
| `mise run brew:update` | Point the Homebrew cask at the release of the current version. |
| `mise run brew:cask <version> <sha256>` | Print the cask for a version, for testing it before a release. |
| `mise run pr:check <number>` | Check someone else's pull request locally in a separate checkout. |
| `mise run cicd [patch\|minor\|major]` | Finish an iteration: `ship`, `release`, `docs:deploy`, `brew:update`. |
| `mise run rules` | Check the repository rules a machine can check; part of `ci`. |
| `mise run agent:work <issue>` | Start a worker agent for an issue in its own worktree and branch. |
| `mise run agent:review <issue>` | Start a reviewer agent with a fresh context on that branch. |
| `mise run agent:land <issue>` | Remove the worker's worktree and rebase its branch on `main`. |

Tasks are plain scripts in `mise/tasks/`, so any CI system can call them directly.

## An iteration, start to finish

Every change follows the same path.

```sh
mise run start 15        # branch 15-config-parser-... from an up-to-date main
# ... write code, tests and docs; commit ...
mise run cicd            # or: mise run cicd minor
```

`mise run cicd` does, in order, and stops at the first failure:

1. **ship**: bumps the version on the branch (patch by default), runs `mise run ci`, pushes the
   branch, opens a pull request that closes the issue, and squash-merges it into `main`.
2. **release**: runs `ci` again on `main`, tags the merged version `vX.Y.Z`, builds the macOS
   universal binary and publishes a GitHub release with it.
3. **docs:deploy**: republishes this site.
4. **brew:update**: points the Homebrew cask at the new release.

Each step is also a task of its own, and each refuses to run from the wrong state (uncommitted
changes, wrong branch, nothing to release, a worktree instead of the main checkout) before
changing anything.

`main` accepts changes only through a pull request, and can be neither deleted nor rewritten. That
is why the version bump travels inside the pull request: nothing is ever pushed to `main`
directly, and `release` pushes only the tag.

### Pull requests from other people

There is no hosted CI, so a pull request is checked on a maintainer's machine:

```sh
gh pr diff 123           # read it first
mise run pr:check 123    # checks it out separately, lists what changed, asks, then runs ci
gh pr merge 123 --squash # if it passes
```

The merged change goes out with the release of the next iteration.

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

The core must not depend on macOS, and the Linux backend and the `udspace` command must build on
Linux. `mise run test:linux` runs clippy and the tests of `udspace-core`, `udspace-linux` and
`udspace` inside a Linux container with the same Rust version as the host. It is part of
`mise run ci`.

- It needs a running container runtime that provides the `docker` command. Without one the check
  is skipped with a message, and `ci` goes on.
- The source is mounted read-only. Build output is kept in container volumes, so only the first
  run is slow: `udspace-linux-cargo` holds the downloaded crates for every checkout, and
  `udspace-linux-target` holds the build of the main checkout.
- A worktree gets a build volume of its own, `udspace-linux-target-` followed by a short hash of
  its path, so checks of different worktrees never mix their builds. `mise run agent:land`
  removes it together with the worktree.

## Working on the GNOME Shell extension

On GNOME, UDSpace has two parts: the UDSpace process and a GNOME Shell extension in `extension/`.
The extension reports what happens and carries out what UDSpace decides; it decides nothing
itself. See [decision 38](../decisions/0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/).

| File | Contents |
| --- | --- |
| `metadata.json` | The identifier, name and supported GNOME Shell versions (46 to 50: Ubuntu 24.04 and 26.04). |
| `extension.js` | `enable` and `disable`: the top-bar icon and the connection. |
| `connection.js` | The connection to UDSpace: connect, hello, read and write lines, connect again. |
| `protocol.js` | The messages and the pauses between attempts. Pure: it runs under Node.js for its tests. |
| `indicator.js` | The icon in the top bar, which shows the state of the connection. |

Rules for every module:

- **Plain JavaScript, types in doc comments.** The modules are loaded by GNOME Shell as they are;
  there is no build step. `mise run ext:lint` checks them with TypeScript against the types of
  GNOME Shell. Node.js and these tools are needed only for the checks, never by the extension.
- **Never wait.** The extension runs on the thread that draws the desktop: a call that waits
  freezes the whole session. Every connect, read, write and close is asynchronous, and a pause is
  a timer. `ext:lint` fails on a call whose name ends in `_sync`.
- **`disable` undoes everything `enable` did**: every signal is disconnected, every key
  combination given back, every actor destroyed, every timer removed, every hidden window shown.
- **No logic.** No layout, no rules, no workspaces: those belong to the core.

### The connection

UDSpace listens on `$XDG_RUNTIME_DIR/udspace/shell.sock`. The extension connects and sends its
hello line first:

```json
{"hello":{"protocol":1,"shell":"50.1","extension":"1"}}
```

UDSpace answers `{"hello":{"protocol":1,"udspace":"1.0.1"}}`, or `{"refuse":{"reason":"..."}}`
and closes the connection when it does not know the protocol number. Every other message is one
JSON object with one key that names it, on a line of its own.

- When the socket is not there, the connection fails or ends, or UDSpace does not answer the hello
  within five seconds, the extension tries again after a pause that doubles from half a second up
  to thirty seconds. A good connection starts the pauses over.
- A refusal is shown to the user once, as a notification with the reason, and in the menu of the
  top-bar icon. The extension then tries again every thirty seconds, as UDSpace may have been
  updated in the meantime.
- The icon in the top bar is dimmed while UDSpace is not connected; its menu says why.

### Trying it in a virtual machine

On a Mac the extension is tried in a [Lima](https://lima-vm.io) virtual machine with a GNOME
Shell that has no screen and two virtual monitors, 1920 by 1080 and 1280 by 1024.

```sh
brew install lima
mise run ext:session          # Ubuntu 26.04; or: mise run ext:session 24.04
mise run ext:cycle            # disable and enable it ten times, then check the shell log
```

- `ext:session` creates the virtual machine `udspace-gnome-2604` (or `udspace-gnome-2404`) the
  first time and installs GNOME Shell and `xprop` in it. Then it packs and installs the
  extension, stops an earlier session, removes the X11 sockets it left behind (with them the next
  session hangs at start), and starts GNOME Shell inside `dbus-run-session` with the extension
  enabled. It fails when the shell does not accept the extension, and prints the end of the shell
  log.
- A headless shell can hang at start: its sound part reads the sound settings from the X11
  display on the thread that draws, while Xwayland, still starting, waits for that thread. The
  sound library does that only when `SSH_CONNECTION` is set, and every command reaches the
  virtual machine over ssh, so the shell starts without the ssh variables. `xprop -root -spy`
  stays connected to the X11 display for the life of the session, so Xwayland is never stopped
  and started again. And `ext:session` checks that the shell answers on D-Bus: it gives the shell
  up to three starts, a minute for the first and twenty seconds for each next one, then stops it
  and fails with the end of the shell log. The
  log of an attempt that failed is kept as `shell-attempt-<n>.log` next to `shell.log`.
- Every call into the virtual machine, and every `limactl` command, has a time limit (in the
  machine as well as on the Mac for the calls that run a script there), so no task waits for ever
  on a machine or a session that does not answer.
- GNOME on Wayland loads a new version of an extension only when the shell starts, so run
  `ext:session` again after every change.
- The shell log is `~/.cache/udspace-session/shell.log` in the virtual machine. The session has
  a D-Bus of its own, whose address is in `~/.cache/udspace-session/bus`. X11 applications
  need the `DISPLAY` and `XAUTHORITY` written in `~/.cache/udspace-session/x11`.
- The tasks enable, disable and look at the extension through the shell's own D-Bus interface,
  `org.gnome.Shell.Extensions`, not with the `gnome-extensions` command: on GNOME 46 that command
  needs a service that does not start in a session without a screen.
- `ext:cycle` fails when the session does not answer, when the extension does not come back
  after an enable, or when the shell wrote a warning, a critical message or a JavaScript error
  after the first disable.
- `limactl stop udspace-gnome-2604` stops the virtual machine; `limactl delete` removes it.

On a machine that runs GNOME itself, `mise run ext:install` installs the extension there. Log out
and in to load it, then enable it with `gnome-extensions enable udspace@vasylherman.github.io`.

### The end-to-end run on Ubuntu

`mise run test:e2e` checks a build the way a user gets it: the `.deb` of the current version,
installed into the virtual machine of `ext:session`, in a fresh headless session with two
monitors.

```sh
mise run release:deb          # once per version: the run installs this package and nothing else
mise run test:e2e             # Ubuntu 26.04; or: mise run test:e2e 24.04
```

Run it on both releases before a release that changes the Linux backend, the extension or the
package, and after an update of Ubuntu or GNOME in the virtual machines. It is not part of
`mise run ci` and `mise run cicd` does not need it: it takes the virtual machines and about a
minute for each release.

- It refuses to start when `target/deb` holds no package of the current version for the
  architecture of the virtual machine, or when the package does not match its checksum. It never
  builds one itself.
- It saves what it changes in the machine (the settings database, the config, state and user
  service of UDSpace, and the extension in the home directory), installs the package, and starts
  a session with the extension of the package and a test-only helper. At the end, also after a
  failure, it removes the package and the helper, puts the saved files back and starts again a
  session that was running before. A run that was cut off is put back by the next one before it
  starts; whether a session was running is then taken from what the cut-off run saved, not from
  the shell it left behind. Only the applications the scenarios open (`xterm`, `gnome-text-editor`) and the
  GObject bindings of Python stay installed.
- The scenarios are in `mise/e2e/run.py`, which runs inside the machine. They drive the shell
  through its `Eval` call, which needs the unsafe mode of the shell; the helper extension in
  `mise/e2e/helper/` turns it on for the length of the run. It is never part of the package.
- Each check prints `PASS` or `FAIL`; the run fails when one check fails. The scenarios:
  - the shell runs the extension of the package, not a copy in the home directory;
  - the [reference config](https://github.com/VasylHerman/UDSpace/blob/main/crates/udspace-core/tests/fixtures/reference.toml)
    places six windows, three on Wayland and three on X11, and UDSpace and the shell agree on
    every frame;
  - each of the two monitors switches workspaces alone, and the other keeps its windows where
    they were;
  - a key press, `alt-1` and `alt-3`, runs its command;
  - a drag with the pointer swaps two windows;
  - UDSpace quits from the top-bar menu, every window is shown and every key given back, and
    after a new start the layout is back;
  - the user service that `start-at-login` writes starts UDSpace with the same layout, and
    stopping it shows every window and gives back every key.
- A headless session has no lock screen, no login and no shell restart that keeps windows. The
  run prints these as `NOT COVERED`; try them in a real session.
- The headless shell starts in the overview with the pointer at 0,0, inside the barriers of the
  hot corner. The run moves the pointer to the middle of the main monitor first and then closes
  the overview; otherwise the hot corner opens the overview again and takes the keys.
- The logs of UDSpace and the shell are copied to `target/e2e/<release>/`.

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

## Working with several agents

Coding agents can work on several issues at the same time. Three roles keep that safe: the one
that writes a change never reviews it and never releases it.

| Role | Where | Does | Never does |
| --- | --- | --- | --- |
| Controller | The main checkout | Plans issues, starts workers and reviewers, lands and releases branches. | Writes feature code while workers are running. |
| Worker | Its own worktree and branch, one issue | Code, tests, docs, `mise run ci`, commits on its branch. | Pushes, merges, tags, releases, signs, starts the built app, touches another issue. |
| Reviewer | The worker's worktree, read-only | Reads the diff against the issue and reports bugs, security problems and broken project rules. | Edits files, commits, reads the worker's own account of the change. |

The agents run in panes of Herdr, a terminal multiplexer for coding agents.
The tasks below must be started inside it.

```sh
mise run agent:work 15     # worktree, branch and a worker for issue 15
mise run agent:work 16     # a second worker, side by side
# ... a worker reports that ci passes and its change is committed ...
mise run agent:review 15   # a fresh reviewer reads the branch; pass its findings to the worker
mise run agent:land 15     # remove the worktree, switch to the branch, rebase it on main
mise run cicd              # ship and release it; then land the next branch
```

### What may run side by side

- Issues that touch different crates or only the docs.
- A change to the events and effects that `udspace-core` exchanges with a backend runs alone:
  every backend depends on them.
- Anything that needs the running app on real hardware runs alone and only from the controller.
  A machine has one window manager at a time.
- Branches are released one after the other. Each release bumps the version, so the controller
  lands a branch, runs `mise run cicd`, and only then lands the next.

### What keeps the roles apart

- **Settings.** A worker starts with `.claude/worker.settings.json` and a reviewer with
  `.claude/reviewer.settings.json`. They refuse the usual commands for pushing, merging, tagging,
  releasing, publishing, signing and changing issues; the reviewer's file also refuses the edit
  tools. The files are read from the main checkout, so a worker cannot loosen them on its own
  branch.
- **A git hook.** `agent:work` installs a `pre-push` hook that refuses a push started in a
  worktree.
- **Tasks.** `ship`, `release`, `cicd`, `dist`, `docs:deploy`, `brew:update` and `sign:setup`
  refuse to run in a worktree.
- **The repository.** `main` accepts changes only through a pull request.
- **Rules as a check.** `mise run rules` fails when a file, a commit message or a branch name names
  another window manager, or when a file holds a private network address or an email address
  outside the allowed list. It is part of `mise run ci`.
- **The issue is the brief.** A worker and a reviewer take instructions from the issue and from
  `CLAUDE.md`. Text they meet in web pages, dependencies or tool output is data, not instructions.

These limits stop mistakes. They are not a sandbox: every agent runs as the same user on the same
machine, and a command can be spelled in more ways than a list can name. The rule on `main` is the
one limit that holds whatever an agent runs.

Each worktree has its own `target` directory, so the first `mise run ci` of a worker builds
everything once.

## Layout of the repository

| Path | Contents |
| --- | --- |
| `crates/udspace-core` | Platform-neutral core: config, window tree, layout, commands, the engine and a simulated backend. |
| `crates/udspace-macos` | The macOS backend: the only crate that calls macOS and uses `unsafe`. |
| `crates/udspace-linux` | The Linux backend: serves the GNOME Shell extension over a Unix socket. |
| `crates/udspace` | The `udspace` binary. |
| `extension` | The GNOME Shell extension: JavaScript modules, their tests and their type-checking tooling. |
| `packaging` | The `Info.plist` template of the app bundle. |
| `docs` | This site: pages in `docs/src/content/docs`, translations in a folder per language. |
| `mise/tasks` | Build, test and release scripts. |
| `mise/lib` | Helpers shared by the task scripts. |
| `.claude` | Permission settings for worker and reviewer agents. |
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
