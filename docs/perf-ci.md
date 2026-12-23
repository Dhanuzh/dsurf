# dsurf speed on GitHub's Windows runner

Measured by the release workflow (`tools/perf.ps1`, 6 tabs). These machines
vary a lot from run to run, so a release is compared with the median of the
five before it (`tools/perf-compare.ps1`), not with a single one. Later rows
are kept as the `perf` artifact of each release run.

| Version | Date | Build | Sidebar ready (ms) | First page (ms) | 1 tab (MB) | 6 tabs (MB) | Per extra tab (MB) |
|---|---|---|---|---|---|---|---|
| 0.0.9 | 2026-12-13 | installed | 2283 | 2771 | 252.4 | 673.9 | 84.3 |
| 0.0.10 | 2026-12-14 | installed | 2492 | 2650 | 233.7 | 700.6 | 93.4 |
| 0.0.11 | 2026-12-14 | installed | 2322 | 2639 | 265.8 | 518.7 | 50.6 |
| 0.0.12 | 2026-12-15 | installed | 2618 | 2827 | 243.6 | 708.9 | 93.1 |
| 0.0.13 | 2026-12-15 | installed | 2292 | 2798 | 242.8 | 615.4 | 74.5 |
| 0.0.14 | 2026-12-17 | installed | 2384 | 2678 | 252.1 | 672.3 | 84 |
| 0.0.16 | 2026-12-17 | installed | 2687 | 2947 | 248.2 | 708 | 92 |
| 0.0.17 | 2026-12-19 | installed | 2764 | 2985 | 275.9 | 710 | 86.8 |
| 0.0.18 | 2026-12-20 | installed | 2611 | 2930 | 250.2 | 709.9 | 91.9 |
| 0.0.19 | 2026-12-20 | installed | 2580 | 2909 | 252.9 | 593 | 68 |
| 0.0.20 | 2026-12-21 | installed | 2579 | 2876 | 260.7 | 674.2 | 82.7 |
| 0.0.21 | 2026-12-21 | installed | 2279 | 2684 | 278.4 | 574.5 | 59.2 |
| 0.0.22 | 2026-12-21 | installed | 2660 | 2988 | 256.4 | 702.3 | 89.2 |
| 0.0.23 | 2026-12-21 | installed | 2305 | 2576 | 206.1 | 691.2 | 97 |
| 0.0.24 | 2026-12-22 | installed | 2739 | 3175 | 260.4 | 769.9 | 101.9 |
| 0.0.25 | 2026-12-22 | installed | 2520 | 2924 | 257.1 | 745.8 | 97.7 |
