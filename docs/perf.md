# dsurf speed

Measured with `tools/perf.ps1` before each release on the same PC: startup
is the median of 3 starts with a fresh profile; memory is the private
working set of dsurf and its WebView2 processes, Wikipedia pages, after
the pages settle.

| Version | Date | Build | Sidebar ready (ms) | First page (ms) | 1 tab (MB) | 10 tabs (MB) | Per extra tab (MB) |
|---|---|---|---|---|---|---|---|
| 0.0.8 | 2026-12-13 | release | 2015 | 2286 | 325.5 | 903.6 | 64.2 |
| 0.0.26 | 2026-12-23 | prof | 1952 | 2389 | 370 | 980.9 | 67.9 |

Releases measured on GitHub's machines: [perf-ci.md](perf-ci.md). Their
numbers are not comparable with the ones here.

## Where the extra memory of one tab comes from (2026-12-23)

One Wikipedia tab, private memory, 2 to 3 runs per release on the same PC:

| 0.0.8 | 0.0.12 | 0.0.16 | 0.0.19 | 0.0.21 | 0.0.23 | 0.0.25 |
|---|---|---|---|---|---|---|
| 326 | 333 | 352 | 338 | 334 | 360 | 361 |

No single release is to blame. dsurf went from 4 page processes to 7: the
command bar, the bookmarks bar and a blank tab are made ahead of time so they
open at once, about 9 to 15 MB each, and their drawing takes more of the
graphics process. Hidden panels now give back what they do not need after
15 s (362 against 366 MB, within the noise of two runs each).

Tried and left out: no spare tab (365.1 against 365.1 MB); a 64 MB limit on
graphics memory (357.1 MB); all of dsurf's panels in one process (334 against
359 MB in one run), because a busy Library or Settings page would then make
the sidebar stutter, and a crash would take all of them down.

## Where the start goes (2026-12-23)

Of about 1.2 s until the sidebar shows, 1.05 s was WebView2 starting its two
process groups one after the other (dsurf's own pages, then the web pages);
dsurf's own code takes under 0.1 s. They now start side by side: sidebar
1.22 to 1.13 s, first page 1.49 to 1.40 s (medians, profile already in use).

## Memory over time (2026-12-23)

`tools/long-run.mjs` found the sidebar's process growing without end: one
handle and about 30 KB per command sent to dsurf, because WebView2 keeps a
`fetch` reply whose body was never read. Read, 6000 commands in a row leave
no handle behind per command (281 at the start, 335 at the end).

With 15 tabs open, and a tab, Settings, the command bar and the side panel
opened and closed every 6 s: before, 1105 MB after 14 minutes and still
climbing; after, 994 MB at 12 minutes and 1007 MB at 24, moving up and down.
Handles still rise by 2 to 3 per round over all processes.
