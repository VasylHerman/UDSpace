# Summary

[Introduction](introduction.md)

# User guide

- [Install](install.md)
- [Configuration](configuration.md)
- [Commands](commands.md)
- [Window rules](window-rules.md)
- [Multiple monitors](monitors.md)
- [Linux](linux.md)

# Project

- [Status and roadmap](roadmap.md)
- [Design](design.md)
- [Decisions](decisions.md)
  - [1. The core is pure and has one owner of state](decisions/0001-the-core-is-pure-and-has-one-owner-of-state.md)
  - [2. Platform backends sit behind one trait; macOS first](decisions/0002-platform-backends-sit-behind-one-trait-macos-fir.md)
  - [3. On macOS, use the Accessibility API and emulate workspaces](decisions/0003-on-macos-use-the-accessibility-api-and-emulate-w.md)
  - [4. One worker thread per application, with timeouts, plus periodic reconciliation](decisions/0004-one-worker-thread-per-application-with-timeouts.md)
  - [5. Sizes are proportions and layout is a pure function](decisions/0005-sizes-are-proportions-and-layout-is-a-pure-funct.md)
  - [6. Config is one TOML file at ~/.config/udspace/udspace.toml](decisions/0006-config-is-one-toml-file-at-config-udspace-udspac.md)
  - [7. Application quirks are data, not code](decisions/0007-application-quirks-are-data-not-code.md)
  - [8. One binary, one process, a Unix socket for the CLI](decisions/0008-one-binary-one-process-a-unix-socket-for-the-cli.md)
  - [9. The layout is persisted and restored](decisions/0009-the-layout-is-persisted-and-restored.md)
  - [10. A broken invariant is repaired and logged, never a panic](decisions/0010-a-broken-invariant-is-repaired-and-logged-never.md)
  - [11. Homebrew tap and a self-signed app bundle for now](decisions/0011-homebrew-tap-and-a-self-signed-app-bundle-for-no.md)
  - [12. Mise tasks are the build system; docs are mdBook on GitHub Pages](decisions/0012-mise-tasks-are-the-build-system-docs-are-mdbook.md)
  - [13. Every iteration ships; release notes are the changelog](decisions/0013-every-iteration-ships.md)
- [Development](development.md)
