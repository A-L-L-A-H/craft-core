# Security policy

## Reporting a vulnerability

Report it privately, not in a public issue: use [Report a vulnerability](https://github.com/A-L-L-A-H/craft-zero/security/advisories/new) on GitHub. Say what an attacker could do, how to reproduce it, and which version you run (`craft-zero --version`).

Fixes go into the latest release only.

## What CraftZero defends against

The board has no logins, so it relies on who can reach it:

- By default it listens on `127.0.0.1`, this machine only. With `listen = "0.0.0.0"` in `config.toml`, anyone who can reach the port can read and change the board and use its MCP endpoint.
- It answers only `localhost`, IP addresses, the names listed in `hosts` and this machine's own names on the network, so a web page cannot reach it through DNS rebinding.
- Opening files and changing sharing are for this computer only. With `hosts` set, a request on a listed name, or one a proxy marks as forwarded, counts as another computer even from `127.0.0.1`. A proxy in front must add `X-Forwarded-For` or `X-Forwarded-Host`.
- It refuses browser requests sent from any page other than the board itself.
- A Content Security Policy allows scripts only from the board, so even a bug in the Markdown renderer cannot run injected script.

A way around any of these is a vulnerability.
