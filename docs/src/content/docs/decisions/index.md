---
title: "Decisions"
---

Each architecture or technical decision is one short page: the context, what was decided, and what
follows from it. A decision is added or edited in the same commit as the code that depends on it,
so the history of this folder is the history of the design.

Questions that are still open are discussed in
[issues labelled `open-question`](https://github.com/VasylHerman/UDSpace/issues?q=is%3Aissue+label%3Aopen-question).
When one is settled it becomes a page here and the issue is closed with a link to it.

| # | Decision | Status |
| --- | --- | --- |
| [1](0001-the-core-is-pure-and-has-one-owner-of-state/) | The core is pure and has one owner of state | Accepted |
| [2](0002-platform-backends-sit-behind-one-trait-macos-fir/) | Platform backends sit behind one trait; macOS first | Accepted |
| [3](0003-on-macos-use-the-accessibility-api-and-emulate-w/) | On macOS, use the Accessibility API and emulate workspaces | Accepted |
| [4](0004-one-worker-thread-per-application-with-timeouts/) | One worker thread per application, with timeouts, plus periodic reconciliation | Accepted |
| [5](0005-sizes-are-proportions-and-layout-is-a-pure-funct/) | Sizes are proportions and layout is a pure function | Accepted |
| [6](0006-config-is-one-toml-file-at-config-udspace-udspac/) | Config is one TOML file at ~/.config/udspace/udspace.toml | Accepted |
| [7](0007-application-quirks-are-data-not-code/) | Application quirks are data, not code | Accepted |
| [8](0008-one-binary-one-process-a-unix-socket-for-the-cli/) | One binary, one process, a Unix socket for the CLI | Accepted |
| [9](0009-the-layout-is-persisted-and-restored/) | The layout is persisted and restored | Accepted |
| [10](0010-a-broken-invariant-is-repaired-and-logged-never/) | A broken invariant is repaired and logged, never a panic | Accepted |
| [11](0011-homebrew-tap-and-a-self-signed-app-bundle-for-no/) | Homebrew tap and a self-signed app bundle for now | Accepted |
| [12](0012-mise-tasks-are-the-build-system/) | Mise tasks are the build system; docs are published to GitHub Pages | Accepted |
| [13](0013-every-iteration-ships/) | Every iteration ships; release notes are the changelog | Accepted |
| [14](0014-the-docs-site-is-built-with-starlight/) | The docs site is built with Starlight | Accepted |
| [15](0015-the-config-is-validated-by-hand-and-reports-every-problem/) | The config is validated by hand and reports every problem | Accepted |
| [16](0016-commands-and-key-names-have-one-definition/) | Commands and key names have one definition | Accepted |
| [17](0017-the-window-tree-is-an-arena-that-can-repair-itself/) | The window tree is an arena that can repair itself | Accepted |
| [18](0018-a-workspace-belongs-to-the-monitor-it-was-last-put-on/) | A workspace belongs to the monitor it was last put on | Accepted |
| [19](0019-the-core-is-an-engine-that-turns-events-into-effects/) | The core is an engine that turns events into effects | Accepted |
| [20](0020-the-macos-backend-uses-generated-framework-bindings/) | The macOS backend uses generated framework bindings | Accepted |
| [21](0021-releases-are-signed-with-a-self-signed-certificate/) | Releases are signed with a self-signed certificate | Accepted |
| [22](0022-each-application-is-asked-from-its-own-thread/) | Each application is asked from its own thread | Accepted |
| [23](0023-hidden-windows-are-parked-past-the-edge-of-their-monitor/) | Hidden windows are parked past the edge of their monitor | Accepted |
| [24](0024-the-command-line-talks-to-udspace-over-a-socket-file/) | The command line talks to UDSpace over a socket file | Accepted |
| [25](0025-key-bindings-use-the-hotkey-service-of-macos/) | Key bindings use the hotkey service of macOS | Accepted |
| [26](0026-a-focus-order-holds-back-late-focus-reports/) | A focus order holds back late focus reports | Accepted |
| [27](0027-windows-are-classified-from-recorded-attributes/) | Windows are classified from what their application says, checked against recordings | Accepted |
| [28](0028-a-window-missing-from-the-list-is-not-always-closed/) | A window missing from the list of its application is not always closed | Accepted |
| [29](0029-a-monitor-is-identified-by-its-display/) | A monitor is identified by its display, not by its name | Accepted |
| [30](0030-the-config-file-is-looked-at-once-a-second/) | The config file is looked at once a second | Accepted |
| [31](0031-udspace-looks-away-while-the-screen-is-not-in-use/) | UDSpace looks away while the screen is not in use | Accepted |
| [32](0032-the-layout-is-kept-in-a-file-and-windows-are-found-by-application-and-title/) | The layout is kept in a file and windows are found by application and title | Accepted |
| [33](0033-a-drag-is-read-when-the-button-is-let-go/) | A drag is read when the button is let go | Accepted |
| [34](0034-focus-follows-a-pointer-that-came-to-rest/) | Focus follows a pointer that came to rest | Accepted |
| [35](0035-windows-in-the-fullscreen-of-macos-are-found-by-number/) | Windows in the fullscreen of macOS are found by number | Accepted |
| [36](0036-udspace-draws-one-window-of-its-own-a-message-panel/) | UDSpace draws one window of its own: a message panel | Accepted |
| [0037](0037-events-are-lines-of-versioned-json-worked-out-by-comparing-the-state/) | Events are lines of versioned JSON, worked out by comparing the state | Accepted |
| [38](0038-on-gnome-a-shell-extension-carries-out-what-the-core-decides/) | On GNOME a shell extension carries out what the core decides | Accepted |
| [39](0039-platform-tables-are-laid-over-the-shared-config/) | Platform tables are laid over the shared config | Accepted |
| [40](0040-a-window-that-needs-more-room-takes-it-from-its-neighbour/) | A window that needs more room takes it from its neighbour | Accepted |
| [41](0041-gnome-shortcuts-in-the-way-are-turned-off-only-while-udspace-binds-them/) | GNOME shortcuts in the way are turned off only while UDSpace binds them | Accepted |
| [42](0042-on-linux-udspace-is-a-user-service-and-the-extension-stays-through-the-lock-screen/) | On Linux UDSpace is a user service and the extension stays through the lock screen | Accepted |
| [43](0043-focus-in-a-direction-counts-a-floating-window-beside-the-tile-under-it/) | Focus in a direction counts a floating window beside the tile under it | Accepted |
| [44](0044-the-start-page-is-a-product-page-outside-the-docs-layout/) | The start page is a product page outside the docs layout | Accepted |
| [45](0045-ordinary-windows-of-apps-without-a-dock-icon-float/) | Ordinary windows of apps without a Dock icon float | Accepted |
