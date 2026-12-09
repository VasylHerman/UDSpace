---
title: "13. Every iteration ships; release notes are the changelog"
---

**Status:** Accepted · 2026-12-09

## Context

A release process that is only exercised at the end of a project fails at the end of the project.
A changelog kept by hand in a separate file repeats what the history already says and drifts from
it.

## Decision

Every iteration starts from an issue and ends with `mise run cicd`: run all checks, squash-merge
the pull request that closes the issue, bump the version, tag, publish a GitHub release with the
built binary, republish the docs, and update the Homebrew cask. Tags and releases exist from
the first version.

There is no hand-written `CHANGELOG.md`. Release notes are generated from the pull requests merged
since the previous release and grouped by label.

## Consequences

- The path from a merged change to an installed binary is tested on every iteration.
- Pull-request titles and issue labels must be written for readers, because they become the
  release notes.
- Before 1.0 an iteration is a patch release; a minor release marks a finished milestone.
- Until an Apple Developer ID exists, released binaries carry an ad-hoc signature.
- UDSpace is published as a cask, not a formula. A formula without prebuilt bottles counts as a
  source build, and Homebrew refuses it on a Mac whose developer tools are outdated.
- The steps are plain scripts, so moving them into a CI service later changes where they run, not
  what they do.
