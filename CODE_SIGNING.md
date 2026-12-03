# Code signing policy

Windows releases of dsurf are to be signed with a code-signing certificate, so Windows can tell that a download really comes from this project.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

*Status: application in progress. Releases are unsigned until the SignPath Foundation certificate is issued.*

## What is signed

Only binaries built from this repository's source by the [release workflow](.github/workflows/release.yml), on GitHub-hosted runners, from a tagged commit:

- `dsurf.dll`: the browser (this repository's Rust code)
- `dsurf-mcp.exe`: the MCP bridge (this repository's Rust code)
- `dsurf.exe`: the launcher. It is the Chromium Embedded Framework's `bootstrap.exe`, taken unchanged from the CEF distribution except for dsurf's icon, product name and version information, because Chromium's sandbox requires it.

Third-party files shipped next to them (`libcef.dll`, `chrome_elf.dll`, the Vulkan, DirectX and ICU files) come unchanged from the [CEF](https://bitbucket.org/chromiumembedded/cef) binary distribution and are not signed by this project.

Every signing request is approved by hand. Nothing is signed outside a release.

## Team roles

dsurf currently has one maintainer, who holds every role:

| Role | Members |
|---|---|
| Committers and reviewers | [Dhanuzh](https://github.com/Dhanuzh) |
| Approvers | [Dhanuzh](https://github.com/Dhanuzh) |

Changes from other contributors are merged only after review by a committer. All team members use multi-factor authentication for GitHub and SignPath.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it, except for the automatic connections listed in the [privacy policy](PRIVACY.md) (ad-blocking filter list updates). dsurf has no telemetry.
