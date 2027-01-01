# Security Policy

## Supported versions

Oryn updates itself to the latest release, and only the latest release gets security fixes. It has not reached 1.0 yet, so anything older is unsupported.

| Version | Supported |
| --- | --- |
| Latest release | Yes |
| Anything older | No |

## Reporting a vulnerability

Please don't open a public issue for a security problem.

Report it privately through GitHub: open the [Security tab](https://github.com/og-response/Oryn/security/advisories) and click **Report a vulnerability**. That starts a private advisory only the maintainer can see.

I'll acknowledge it as soon as I can and keep you posted while I work on a fix. Please give me a reasonable window to release one before you write about it in public.

## How Oryn is built

Oryn is a native desktop program written in Rust. It draws its own window and widgets through Organza; there is no web view, no HTML or JavaScript, and no IPC bridge. The usual web surface — a Content Security Policy, the DOM, XSS, a renderer talking to a backend — does not exist here. The window crate is `#![forbid(unsafe_code)]`; `unsafe` lives only in the platform and OS-facing layers.

What the app leans on:

- **File operations.** A copy or a move is written under a hidden name and then renamed into place, so nobody sees half a file and a failed one leaves nothing behind. Delete and the file listing follow no symlink and do not cross into another disk mounted inside a folder, so an action stays inside what you pointed it at. These are best-effort against a local attacker racing you for write access to the same folder; they do not claim to close every filesystem TOCTOU.
- **Previews.** Quick View shows the contents of files you did not write — text, Markdown and images. Image decoding is bounded in size, and a link in a previewed Markdown file does nothing when clicked: it opens no URL and runs no program.
- **Updates.** Oryn updates only from its own GitHub releases. The checksums of a release are signed twice, with Ed25519 and with ML-DSA-65, which a quantum computer is not known to break. The private keys exist only as repository secrets and in the maintainer's own backup. Oryn requires both signatures before it downloads the program, and checks the SHA-256 of the download afterwards. A release that lacks a signature, is signed with a wrong key, or whose checksum does not match is refused.

## Scope

In scope:

- Escaping the folder you are acting in, or following a link out of it, to read or change files elsewhere.
- Running code from opening, listing or previewing a file.
- Getting Oryn to install an update that its signature or checksum should have rejected.
- Leaking your files or other data off the machine.

Out of scope:

- Anything that needs an account on, or physical access to, a machine you do not already control (Oryn runs with your own file access by design).
- Social engineering.
- Making the app slow, hang or crash on a pathological file, with no other effect.
- Problems that appear only with settings or input an attacker cannot reach.
