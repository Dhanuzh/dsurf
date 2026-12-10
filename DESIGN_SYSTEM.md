# dsurf design system

Every dsurf surface (the sidebar, the command bar, the start page, docked panels and page tabs like Settings, Library and Work) is an HTML page served from `crates/dsurf/ui`. They share one stylesheet of tokens and controls, `theme.css`, and one script, `theme.js`, that applies the user's mode and the current space's colours. A change to a token changes every surface.

## Principles

- **The page is the hero.** Chrome is a slim sidebar and a floating card for the page. Panels open on demand and close with `Esc`.
- **Quiet surfaces, no accent by default.** Graphite (dark) or paper (light) surfaces; the brightest neutral ("lit") marks focus, selection and primary actions. An accent or the space colour is opt-in and never floods a whole surface.
- **Depth through light, not borders.** Cards and popovers use soft shadows and hairline insets instead of strong outlines.
- **Every control works.** No placeholder buttons. A feature that cannot run in the current setup (for example the agent without a model) says why and how to enable it.
- **Keyboard first.** Every action has a command in the command bar (`Ctrl+K`). Most have a shortcut, and every shortcut can be rebound.

## Colour

Tokens live on `:root` in `theme.css`. Dark is the default. Light applies with `data-theme="light"` or by following the system.

| Token | Dark | Light | Use |
|---|---|---|---|
| `--bg` | `#1f1f22` | `#e6e6e9` | Window and sidebar (chrome) |
| `--bg-solid` | `#1a1a1d` | `#f1f1f3` | Page backgrounds |
| `--panel-2` / `--raised` | `#26262a` | white | Inputs, raised fills |
| `--pop` | `rgba(47,47,52,.97)` | near-white | Cards, menus, popovers |
| `--row-hover` / `--row-active` | white 4% / 7.5% | ink equivalents | Row states (active rows add `--row-rim`) |
| `--control` / `--field` / `--field-ring` | | | Buttons, inputs, focused input ring |
| `--text` / `--text-2` / `--muted` | `#f4f4f6` / 68% / 44% | `#1c1c1f` / … | Text hierarchy |
| `--lit` / `--on-lit` | `#ededf0` / `#161619` | `#222226` / white | The brightest state: primary buttons, switches on, selection |
| `--accent` / `--on-accent` | `--lit` unless an accent is set | same | Focus, selection, primary |
| `--danger` / `--ok` / `--warn` | `#ef8a8e` / `#7fcaa1` / `#dcb977` | | Status |

Radii: `--radius-sm` 8, `--radius-ctl` 10 (controls), `--radius` 12 (rows), `--radius-lg` 18 (cards, menus), `--radius-xl` 22 (panels). Easing `--ease` is `cubic-bezier(.22,1,.36,1)`.

The palette is adapted from Zephium (MPL-2.0): a graphite tonal ladder with **no accent hue by default**. Settings › Appearance can set an accent colour, or "Space colour" to follow each space's colour (the older look, with the `--space-gradient` wash). Text on an accent uses `--on-accent`, never a hard-coded white.

Dark styles (Settings › Look and Feel): **Default** (graphite), **Night** (near-black for OLED), **Colorful** (surfaces take the space colour).

**Space colours** (when the accent follows the space). Each space has a colour, or a theme of up to three colours from the theme picker with harmony rules. `theme.js` sets `--accent`, `--accent-2` and `--accent-3`, and builds `--space-gradient`. That is a wash at the top of the sidebar: 8% + opacity × 60% of the colour, default opacity 0.14. The window frame around the page uses the same mix, so the sidebar and frame read as one surface.

## Typography

- Family: the system font (Segoe UI Variable on Windows, system-ui elsewhere), with the bundled **Inter** as the last fallback. Monospace: Cascadia Code, Consolas or SF Mono.
- Base size `--ui-font` 13 px (user setting 12–15).
- Scale: 11.5 (meta, captions) · 12.5 (secondary) · 13 (body, rows) · 15–16 (inputs on large surfaces) · 20 (stat lines) · 40 (start greeting).
- Weights: 400 body, 500 controls, 600–650 headings and labels.
- Numbers that update (clock, counters) use `font-variant-numeric: tabular-nums`.

## Spacing and shape

- 4 px grid. Rows: 6 px vertical padding inside 8 px-radius hit areas. Cards: 14 px padding, 12 px gaps between cards.
- Radii: `--radius-sm` 8 (rows, buttons), `--radius` 10 (inputs), `--radius-lg` 14 (cards, popovers), `--radius-xl` 20 (large sheets). Pills are fully round.
- Shadows: `--shadow-sm` (controls), `--shadow` (cards), `--shadow-lg` (popovers, the command bar).

## Motion

- Durations: `--d1` 110 ms (hover), `--d2` 170 ms (press, small reveals), `--d3` 260 ms (cards), `--d4` 380 ms (page-level).
- Curves: `--ease` (standard out), `--ease-io` (moves), `--spring` (a light overshoot for things that arrive: tiles, tab drops).
- Entrances: `rise-in` (cards) and `pop-in` (menus). Nothing loops except loading indicators.
- `prefers-reduced-motion` turns transitions and animations off.

## Components

Shared in `theme.css` / `panels.css`:

| Component | Class | Notes |
|---|---|---|
| Icon | `<i data-ic="name">`, `dsurfIcons.ic(name, size)` | Phosphor (regular), sizes `sm` 14, default 16, `lg` 20 |
| Icon button | `.icon-btn` (`.sm`) | 30 px square, needs `title` + `aria-label` |
| Button | `.btn` (`.primary`, `.ghost`, `.danger`) | |
| Link action | `.link-btn` | Accent text, used in card headers |
| Input | `.input` | Focus ring `--focus` |
| Chip | `.chip` | Quick actions on the start page |
| Card | `.scard` with `.sh` header | Start page widgets |
| Row | `.srow` / `.stask` / `.swork` | Icon + title + meta |
| Toast | `#toast` | Optional action button; 2.6 s, 9 s with an action |
| Menu | `#menu .mi` | Context menus in the sidebar |
| Empty state | `.empty`; `.big-empty` with `.e-ic`, `.e-t`, `.e-d` | Says what goes there and offers the one action that fills it |
| Quick access | `#quick .qk` | Labelled icon tiles in the sidebar (Agents, Tasks, Notes, Library), `.on` for the open page, a badge for running agents |
| Settings group | `.nav-group` | Small uppercase header between groups of panes |

**Sidebar** (`index.html`, `app.css`): one header row (compact, back, forward, reload, split, agent, then the window buttons; the empty middle drags the window), the address pill with Shields count, Essentials tiles, the space title, pinned tabs, folders (with icons and live RSS folders), tabs, the quick-access dock (Agents, Tasks, Notes, Library), and the bottom row (settings, profile, spaces, new space, menu). The active tab is a raised light pill (`--tab-active-fill`). Narrow sidebars drop the split button, then the dock labels. Research behind this layout: [docs/ui-research.md](docs/ui-research.md).

**Command bar** (`float.html`): floats over the page (720 px max), with modes for search, commands, rename, ask and share. Empty, it offers quick actions; typed text can go to the agent (`Ctrl+Enter`). Results are grouped under small uppercase headers; commands get an icon tile, pages their favicon, shortcuts a key chip.

**Agent panel** (`agent.html`): Chat, Inbox and History; the tab it works on and the model in use sit above the composer.

**Start page** (`start.html`): greeting, date, time and space; search; quick actions (agent, research, note, tasks); frequent sites; widgets Today, Notes, Recent, Focus & Work. Widgets can be hidden and reordered from the sliders button (saved per profile in the page's local storage).

## Accessibility

- Every icon-only control has `title` and `aria-label`.
- Focus is always visible (`--focus` ring, 2 px accent).
- Text contrast: `--text-2` on `--bg` is at least 7:1 in both modes (about 8.6:1 dark, 7.1:1 light). `--muted` is for non-essential metadata only.
- Every surface is usable without a mouse. `Esc` closes overlays and panels.

## Personalisation

Settings › Look and Feel: mode (system, light, dark), dark style, accent override, UI font size, sidebar side and width, compact mode, new-tab button style and domain-only addresses. Per space: colour or theme, icon and profile. Per site: Boosts (colours, fonts, CSS). For anything else: **Mods** (user CSS in `mods.css`, reloaded live).
