# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :--- |
| Latest release | Yes |

## Security Model & Trust Boundaries

`md2cfl` is designed to process Markdown safely in CI and AI agent pipelines, with defense-in-depth defaults:

- **Offline by default**: Remote HTTP(S) images are kept as URLs unless `--remote-images download` is explicitly passed.
- **SSRF protection**: When `--remote-images download` is enabled, requests and redirects (max 5 hops, 20s timeout, 25 MiB cap) to loopback, RFC 1918 private, link-local (including cloud metadata `169.254.169.254`), and non-HTTP(S) targets are blocked unless `--allow-private-net` is explicitly set.
- **Local asset containment**: Local image and attachment references must resolve inside the input document's directory unless `--allow-outside-root` is explicitly set.
- **Isolated diagram rendering**: Each unique diagram/formula runs in a child process with a cleared environment, a private temporary directory, detached stdout/stderr, and a 120-second hard timeout.
- **SVG & QuickJS hardening**: External URLs, scripts, event attributes, `<foreignObject>`, animations, and preprocessor includes are blocked; embedded QuickJS runs with a 256 MiB memory cap, 4 MiB stack cap, and no filesystem/network/module APIs.
- **Safe publishing**: Output paths reject `..` and symlinks; `.md2cfl.json` SHA-256 manifests protect user-modified and unmanaged files from silent overwrite.

Even with these protections, treat untrusted Markdown inputs with caution and avoid passing `--allow-outside-root` or `--allow-private-net` on untrusted documents.

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via:
1. **GitHub Security Advisories**: Open a private advisory at `https://github.com/Mothanburg/md2cfl/security/advisories/new`, or
2. **Email**: Send details and a minimal reproduction to `James.Y.Hu@outlook.com` with subject `[SECURITY] md2cfl: <summary>`.

You can expect an initial acknowledgement within 72 hours and coordinated disclosure once a fix is ready.
