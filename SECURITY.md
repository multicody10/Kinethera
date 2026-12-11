# Security Policy

## Supported versions

Kinethera is in early development. Security reports are welcome against the current main branch and the latest available build. There is no formal long-term support commitment for older revisions.

## Reporting a vulnerability

Do not open a public issue, pull request or discussion containing an undisclosed vulnerability, working exploit, credentials or private data.

If private vulnerability reporting is enabled, use [GitHub's private security advisory form](https://github.com/multicody10/Kinethera/security/advisories/new). If the form is unavailable, request a private reporting channel from the [repository maintainer](https://github.com/multicody10) without posting vulnerability details publicly.

Include:

- Affected version or commit, Windows version and relevant runtime/backend versions.
- Vulnerability description, prerequisites, potential impact and reproducible steps.
- Minimal, sanitized proof of concept or logs, with sensitive data removed.
- Suggested mitigation if known, and whether the issue is already public.

The maintainer will assess reports as availability permits. No fixed response or remediation SLA is promised. Coordinate disclosure privately and allow reasonable time for investigation and remediation.

## Scope

Relevant issues include unsafe project or media parsing, path traversal, arbitrary file access, command injection, unsafe archive extraction, malicious runtime substitution, dependency vulnerabilities and unintended exposure of local data.

Ordinary rendering defects, out-of-memory errors and quality problems should use the regular issue tracker unless they have a security impact.

## Safe operation

- Obtain the application and setup scripts from the official repository. Prefer a reviewed commit or release.
- Core runtime downloads have pinned SHA-256 hashes. Optional RIFE and Real-ESRGAN archives currently have pinned release URLs but no pinned checksums. Review their provenance before installing.
- Run the application and scripts with ordinary user privileges unless a specific setup dependency requires elevation.
- Treat imported projects, models, media and external executables as untrusted inputs. Maintain backups of valuable project data.
- Keep Windows, GPU drivers, FFmpeg and other runtimes updated to compatible, trusted versions.
- Redact usernames, paths, prompts, private media, tokens and other sensitive information from shared logs.

Local inference reduces exposure to remote services but does not eliminate risks from third party code, malformed files or compromised downloads.
