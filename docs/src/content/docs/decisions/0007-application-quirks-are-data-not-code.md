---
title: "7. Application quirks are data, not code"
---

**Status:** Accepted · 2026-12-09

## Context

Deciding whether something is a normal window, a dialog that should float, or a popup that must be ignored needs per-application exceptions. Compiling those into the binary means every fix needs a release.

## Decision

Classification rules live in a data file that ships with UDSpace and is evaluated by a small rule engine over window attributes. Users can add or override rules in their config. Each rule is covered by a recorded attribute dump of a real window in the test suite.

## Consequences

- A misclassified application can be fixed by the user immediately.
- Adding support for an application is a data change plus one fixture.
- The rule language must stay small: attribute equals, attribute present, application identifier, window level.
