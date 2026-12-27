# Security Policy

## Supported versions

Security fixes are shipped in the latest release of Tenon. Older `0.x` releases do not receive backports; Tenon updates itself automatically (or through your system package manager on Linux).

## Reporting a vulnerability

Please do not open a public GitHub issue for security vulnerabilities.

Instead, report them privately through [GitHub Security Advisories](https://github.com/handcut-sh/tenon/security/advisories/new). Include:

- A description of the issue and its potential impact.
- Steps to reproduce or a proof of concept.
- The affected Tenon version and platform (Windows, WSL, macOS, Linux).

You will receive an acknowledgement as soon as possible, and we will coordinate disclosure once a fix is ready.

## Security notes

- Tenon runs git operations locally using your installed `git` binary, SSH keys, hooks, and credential helpers.
- For WSL repositories, the Windows window communicates with `tenon-agent` over stdin/stdout via `wsl.exe` — no network ports are opened.
- AI commit message generation is off by default, masks values that look like secrets, never sends untracked files, and lets you inspect every request before or after sending.
