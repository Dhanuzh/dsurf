# Privacy policy

dsurf is a web browser. It has **no telemetry**: it does not collect usage data, crash reports or identifiers, and there is no dsurf account or server.

Everything dsurf stores (history, bookmarks, tabs, settings, notes, tasks, time per site, agent chats) stays on your computer, in your dsurf profile folder (`%LOCALAPPDATA%\dsurf` on Windows, `~/.config/dsurf` on Linux) and, for notes, in `Documents/dsurf Notes`.

Text you highlight and articles you save with Read later are kept in the same profile folder. What you enter in Settings › Your Details (name, address, email, phone) is kept in dsurf's settings file, without encryption, and is put into a page only when you ask for it. "Forget this site" also removes that site's highlights; bookmarks and saved articles stay.

## Connections dsurf makes

Besides the websites you open, dsurf connects to other services in these cases:

| When | To | What is sent |
|---|---|---|
| Automatically, about once a day | The hosts of the ad-blocking filter lists (easylist.to, ublockorigin.github.io, fanboy.co.nz, raw.githubusercontent.com, pgl.yoyo.org) | An ordinary download request for the list files |
| Automatically, about twice a day, with Settings › Privacy & Shields › "Warn about dangerous sites" on (the default) | malware-filter.gitlab.io | An ordinary download request for two lists of dangerous sites. The addresses you open are checked on your computer and never sent |
| While you type in the address bar (Ctrl+L) or the Start page search, with Settings › Search › suggestions on (the default; never in private windows) | Your search engine's suggestion service (Google, Bing, DuckDuckGo, Brave or Ecosia) | What you have typed so far, as you type it |
| When you add a calendar (Ctrl+K › Calendar), then every 15 minutes | The address of the calendar link you pasted (Outlook, Google, iCloud…) | An ordinary download request for that calendar file |
| When you watch a part of a page (right-click a tab › This page), as often as you picked | That page's site, by loading your open tab again | What the site gets when you reload it yourself |
| When the agent panel opens before a model is set up | Only your own computer (localhost ports 11434 and 1234), to see whether Ollama or LM Studio is running | A model-list request; nothing leaves the computer |
| When a page or the sidebar shows a site's icon | That website | A request for its favicon |
| When you add a live folder (RSS) | The feed's site | A request for the feed |
| When you click "Check for updates", and (installed Windows copy, "Update automatically" on) a minute after start and every 6 hours | api.github.com (and github.com to download a new installer) | A request for the latest release; no identifier is sent |
| When you use the agent, Work, Translate or Ask with the built-in agent | The provider you chose in Settings › AI Agent: api.anthropic.com, api.openai.com, openrouter.ai, generativelanguage.googleapis.com, or the server address you entered, with **your own** key | Your question and the content of the page or task you asked about. With Ollama or LM Studio on your computer, nothing leaves it |
| When you add an extension from the Chrome Web Store (Settings › Extensions) | Google (`clients2.google.com`) | The extension's ID and the WebView2 version; dsurf downloads the package and checks its signature. After that, the extension's own network use is its own |
| When you press "Load models" or "Test connection" in Settings › AI Agent | The chosen provider | A model-list request, or a one-line test message |
| When you use the agent with dcode-ai | Whatever model dcode-ai is configured to use | As decided by dcode-ai |
| When you start an import | Nothing: other browsers' data is read from your disk | — |

dsurf runs on the system web view (Microsoft Edge WebView2 on Windows, WebKitGTK on Linux). dsurf turns off nothing it cannot control there: WebView2 is part of Windows and may contact Microsoft for its own updates and SmartScreen checks under Microsoft's privacy statement. dsurf itself adds no sign-in, sync or usage statistics.

## Questions

Open an issue at https://github.com/Dhanuzh/dsurf/issues.
