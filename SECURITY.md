# Security policy

## Reporting a problem

Please report security problems privately, not in a public issue:
use **Report a vulnerability** on the repository's Security tab
(https://github.com/Dhanuzh/dsurf/security/advisories/new).

Say what you found, how to reproduce it, and which dsurf version and
Windows or Linux version you used.

## Supported versions

Only the latest release gets security fixes. dsurf updates itself on
installed Windows copies, so stay on the newest one.

## What dsurf relies on

- Web pages run in Microsoft Edge WebView2 (Windows) or WebKitGTK
  (Linux). Their sandbox and security updates come from those engines:
  WebView2 is updated by Windows, WebKitGTK by your distribution.
- dsurf's own screens (sidebar, command bar, Settings…) run on a private
  origin that web pages cannot reach; only they can send dsurf commands.
- The AI agent asks before actions that matter and warns when a page
  hides instructions aimed at AI agents. API keys you paste into dsurf
  are stored in the system keychain when one is available.
- Releases are built by GitHub Actions from the tagged source. Before
  installing an update, dsurf checks the downloaded installer against
  the SHA-256 digest GitHub lists for the release.

See [PRIVACY.md](PRIVACY.md) for what dsurf connects to.
