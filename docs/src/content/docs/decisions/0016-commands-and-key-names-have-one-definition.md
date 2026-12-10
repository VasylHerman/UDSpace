---
title: "16. Commands and key names have one definition"
---

**Status:** Accepted · 2026-12-09

## Context

A command is used in three places: key bindings, window rules and the command line. Its arguments are described in two more: the help text and the docs. Key names are both parsed and documented. Lists kept in several places drift apart.

## Decision

The core holds one table of commands (name, usage, summary, when it fails) and one table of key names. The parsers read these tables, `udspace <command> --help` and `udspace --list-commands` print them, and tests fail when the commands page or the key-names table in the docs, in any language, does not match them.

- A command is parsed into a typed value; writing it back as text gives a command that parses to the same value.
- A key name means a physical key of the keyboard preset, and modifiers are platform-neutral: each backend maps `alt` and `cmd` to its own keys.
- The docs are written by hand and checked by tests, not generated, so translations stay ordinary pages.
- A command text may join commands with `&&`, `||` and `;`, read as a shell reads them: `&&` and `||` left to right with the same precedence, `;` weaker. Each command succeeds or fails, and when it fails is part of its entry in the table. The text is parsed into a chain, and a list of commands in the config is the same chain joined with `;`.

## Consequences

- Adding a command means one entry in the table, one arm in the parser, one example in the tests and one row in each language of the docs; the tests name whatever is missing.
- Commands take words separated by spaces, so a workspace or mode name cannot contain a space.
- `&&`, `||` and `;` are read wherever they stand, so a workspace or mode name cannot contain them.
