# Decisions

Each architecture or technical decision is one short page: the context, what was decided, and what
follows from it. A decision is added or edited in the same commit as the code that depends on it,
so the history of this folder is the history of the design.

Questions that are still open are discussed in
[issues labelled `open-question`](https://github.com/VasylHerman/UDSpace/issues?q=is%3Aissue+label%3Aopen-question).
When one is settled it becomes a page here and the issue is closed with a link to it.

| # | Decision | Status |
| --- | --- | --- |
| [1](decisions/0001-the-core-is-pure-and-has-one-owner-of-state.md) | The core is pure and has one owner of state | Accepted |
| [2](decisions/0002-platform-backends-sit-behind-one-trait-macos-fir.md) | Platform backends sit behind one trait; macOS first | Accepted |
| [3](decisions/0003-on-macos-use-the-accessibility-api-and-emulate-w.md) | On macOS, use the Accessibility API and emulate workspaces | Accepted |
| [4](decisions/0004-one-worker-thread-per-application-with-timeouts.md) | One worker thread per application, with timeouts, plus periodic reconciliation | Accepted |
| [5](decisions/0005-sizes-are-proportions-and-layout-is-a-pure-funct.md) | Sizes are proportions and layout is a pure function | Accepted |
| [6](decisions/0006-config-is-one-toml-file-at-config-udspace-udspac.md) | Config is one TOML file at ~/.config/udspace/udspace.toml | Accepted |
| [7](decisions/0007-application-quirks-are-data-not-code.md) | Application quirks are data, not code | Accepted |
| [8](decisions/0008-one-binary-one-process-a-unix-socket-for-the-cli.md) | One binary, one process, a Unix socket for the CLI | Accepted |
| [9](decisions/0009-the-layout-is-persisted-and-restored.md) | The layout is persisted and restored | Accepted |
| [10](decisions/0010-a-broken-invariant-is-repaired-and-logged-never.md) | A broken invariant is repaired and logged, never a panic | Accepted |
| [11](decisions/0011-homebrew-tap-and-a-self-signed-app-bundle-for-no.md) | Homebrew tap and a self-signed app bundle for now | Accepted |
| [12](decisions/0012-mise-tasks-are-the-build-system-docs-are-mdbook.md) | Mise tasks are the build system; docs are mdBook on GitHub Pages | Accepted |
| [13](decisions/0013-every-iteration-ships.md) | Every iteration ships; release notes are the changelog | Accepted |
