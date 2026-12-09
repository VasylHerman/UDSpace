---
title: "11. Homebrew tap and a self-signed app bundle for now"
---

**Status:** Accepted · 2026-12-09

## Context

macOS ties the Accessibility permission to the code signature. An unsigned binary loses the permission on every rebuild.

## Decision

UDSpace is distributed as an app bundle through a Homebrew tap (`vasylherman/tap`). Until an Apple Developer ID exists, builds are signed with a self-signed certificate; the release task takes the signing identity as a parameter.

## Consequences

- Developers keep the Accessibility permission across rebuilds.
- Other users see a Gatekeeper warning on install and must re-grant Accessibility after an update, until Developer ID signing and notarization are added.
- Switching to a Developer ID is a parameter change, not a rewrite.
