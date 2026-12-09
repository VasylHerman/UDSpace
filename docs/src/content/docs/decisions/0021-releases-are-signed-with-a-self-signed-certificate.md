---
title: "21. Releases are signed with a self-signed certificate"
---

**Status:** Accepted · 2026-12-09

## Context

macOS grants the Accessibility permission to an application identified by its bundle identifier and its signing certificate. An unsigned or ad hoc signed build is a new application after every update, and the user has to approve it again each time. A certificate from Apple avoids that and also removes the warning on first start, but needs a paid developer account.

## Decision

UDSpace is distributed as `UDSpace.app` with the bundle identifier `io.github.vasylherman.UDSpace`, signed with a self-signed certificate named `UDSpace Self-Signed`.

- The certificate lives in a keychain of its own on the release machine. `mise run sign:setup` creates it; `mise run dist` signs with it.
- The signature requirement is the bundle identifier plus the fingerprint of that certificate. Every build signed with it is the same application to macOS, so the permission survives updates.
- The application is not notarized. The Homebrew cask clears the download mark after install so the first start is not blocked.
- On first start UDSpace explains why it needs the permission, opens System Settings at the right place, and continues by itself once the switch is on.
- UDSpace runs without a Dock icon or menu bar item.

## Consequences

- If the certificate is lost or replaced, every user has to approve UDSpace once more. The keychain file and its password must be kept.
- People who download the archive by hand, not through Homebrew, must allow the application in System Settings on first start.
- Moving to a certificate from Apple later needs no change to the application, only another signing identity; users approve UDSpace once more at that point.
- The bundle identifier is permanent for the same reason.
