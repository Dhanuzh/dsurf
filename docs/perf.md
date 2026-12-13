# dsurf speed

Measured with `tools/perf.ps1` before each release on the same PC: startup
is the median of 3 starts with a fresh profile; memory is the private
working set of dsurf and its WebView2 processes, Wikipedia pages, after
the pages settle.

| Version | Date | Build | Sidebar ready (ms) | First page (ms) | 1 tab (MB) | 10 tabs (MB) | Per extra tab (MB) |
|---|---|---|---|---|---|---|---|
| 0.0.8 | 2026-12-13 | release | 2015 | 2286 | 325.5 | 903.6 | 64.2 |
