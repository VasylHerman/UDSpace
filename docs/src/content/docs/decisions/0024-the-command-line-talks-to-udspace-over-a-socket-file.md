---
title: "24. The command line talks to UDSpace over a socket file"
---

**Status:** Accepted · 2026-12-09

## Context

Scripts, other tools and the user at a terminal need to send commands to the running UDSpace and ask it what it knows. Key bindings alone do not cover that.

## Decision

- The same `udspace` program is the client: with a command as its arguments it sends the command to the running UDSpace.
- They talk over a Unix socket file that only its owner may use: `$XDG_RUNTIME_DIR/udspace.sock`, or `/tmp/udspace-<user id>.sock` where the system gives no such directory.
- One request per connection. The request is one line of JSON with the protocol version and the words of the command line. The answer is one line of JSON with the protocol version, an exit code, and the text for standard output and standard error.
- The client checks a command before sending it, so a mistake is reported without a running UDSpace. UDSpace checks it again.
- A command or query runs on the thread that owns the window manager, between two events. What the window manager would have told the user goes back to the command line that sent the command.
- Exit codes: 0 done, 1 understood but nothing changed, 2 not understood or UDSpace not running.
- Queries print tab-separated lines, or JSON with `--json`. The JSON fields are documented and stable; fields may be added.
- A second UDSpace does not start while the socket of the first one answers.

## Consequences

- When the two sides are of different releases and the protocol changed, the answer says to restart UDSpace.
- JSON brings two dependencies into the core, `serde` and `serde_json`. The Linux backend will exchange events and effects in the same format.
- A command waits at most three seconds for the window manager and then reports that it is busy.
- The socket file of a UDSpace that ended abruptly stays behind; the next start replaces it.
