# Security policy

## Supported versions

Termplex is in pre-release. Only the latest release gets security fixes.

## Reporting a vulnerability

Please do not report security problems in public issues. Report them privately: open the repository's **Security**
tab and choose **Report a vulnerability**. Include:

- what an attacker could do, and what they need first (local access, a crafted repository, a hostile SSH host…);
- the steps to reproduce, with the Termplex and Windows versions;
- any proof of concept, logs or screenshots, with your own tokens and passwords removed.

The reply comes in the report's private thread. Please give a fix time to ship before you publish the details.

## Scope

**In scope:** Termplex itself: the desktop app, its Rust core and its UI. For example: a repository, file or message
that makes Termplex run something you did not approve; a permission request answered without you; a secret stored or
logged in plain text; a write on a database connection that is read-only.

**Out of scope:** problems in Claude Code, Codex, Git, OpenSSH, WSL or PostgreSQL themselves; report those to their
own projects. Termplex starts the agent CLIs you install, and what an agent does with the permissions you give it is
governed by that agent and your settings.
