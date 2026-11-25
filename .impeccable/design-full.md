# Design

<!-- impeccable:design-schema 1 -->

Flasharr's visual system: **Cyber-Dark Elite**. Layered glass surfaces, halftone polka-dot
texture, sharp structural corners, cyan primary, near-black grounds. Dark-only. One voice
across dashboard, queue, library, discovery and settings.

This file is the authoritative visual contract. `docs/DESIGN_LANGUAGE.md` holds the
how-to; `core-ui/styles/tokens.css` is the token source of truth. Everything below is
normative for new surfaces and revisions.

## Overview

A self-hosted media acquisition manager read in a dark room. The interface must be
dense (one queue, many sources) but calm (one heading, one primary action per surface).
Cyberpunk vocabulary — glass panes, halftone bleed, cyan signal — serves the job of
making state legible at a glance: green is a finished import, cyan is in flight, amber is
waiting on a rate limit, red is a failure that names its fix.

The audience is one person running their own stack. They know what a Sonarr id is. They
don't need onboarding copy; they need the queue to be scannable and the settings to
answer "is my key working?" without a reload.

## Colors

Token source: `core-ui/styles/tokens.css`. Never invent a hex literal; reach for a token.

### Primitives

| Token | Value | Role |
|---|---|---|
| `--cui-surface-0` | `#010203` | Page ground. Never painted over. |
| `--cui-surface-1` | `#050810` | Recessed panels, empty states. |
| `--cui-surface-2` | `#0a0c12` | Cards, drawer interiors. |
| `--cui-surface-3` | `#0e1018` | Elevated chips. |
| `--cui-surface-hover` | `#ffffff0a` | Hover fill only. |
| `--cui-surface-active` | `#00f3ff1a` | Pressed / selected fill. |
| `--cui-surface-focus` | `#00f3ff0f` | Keyboard focus fill. |
| `--cui-glass` | `#080a0fcc` | Card / modal body + `backdrop-filter: blur(12px)`. |
| `--cui-glass-heavy` | `#040508f2` | Sidebar, header, toasts + `blur(24px)`. |
| `--cui-glass-border` | `#ffffff14` | Default structural border. |
| `--cui-glass-border-active` | `#00f3ff80` | Focus / active border. |
| `--cui-primary` | `#00f3ff` | Signal, focus, in-flight state. |
| `--cui-secondary` | `#00ffa3` | Success, completed, online. |
| `--cui-accent` | `#7000ff` | Media / library tertiary. |
| `--cui-gold` | `#ffb700` | Premium, rating. |
| `--cui-warning` | `gold` | Waiting, rate-limited, partial. |
| `--cui-danger` | `#ff5252` | Failure, destructive action. |
| `--cui-text-primary` | `#e2e8f0` | Headings, body. |
| `--cui-text-secondary` | `#94a3b8` | Secondary labels. |
| `--cui-text-tertiary` | `#718096` | Muted, timestamps. |
| `--cui-text-disabled` | `#ffffff40` | Disabled controls. |

### Accent grammar

- Use `--cui-primary` for **the one thing the visitor should do next** and for focus.
- Use `--cui-secondary` only for **finished / online / imported**. Never for a call to action.
- Use `--cui-danger` only for destructive actions and real failures.
- Tinted surfaces use `color-mix(in srgb, var(--cui-<hue>) N%, transparent)`; never write
  `rgba(0, 243, 255, 0.14)` directly.
- Text glow is one tool, used on the active tab / active sidebar item / live speed readout:
  `text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent)`.

## Typography

| Role | Family | Weight | Tracking | Where |
|---|---|---|---|---|
| Brand / display | **Outfit** | 700–900 | `-0.02em` | Headings, page titles. |
| Body / UI | **Inter** | 400–700 | normal | Body copy, form fields. |
| Mono / data | **JetBrains Mono** | 400–700 | `0.05–0.15em` | Labels, counters, stats, timestamps, step markers. |
| Display hero | **Neotriad** | — | — | Setup welcome only. |

### Scale (fixed rem, not fluid)

- `--cui-text-xs` `0.75rem` — helper text, timestamps
- `--cui-text-sm` `0.875rem` — body, form labels
- `--cui-text-base` `1rem` — default
- `--cui-text-lg` `1.125rem`
- `--cui-text-xl` `1.25rem` — page titles
- `--cui-text-2xl` `1.5rem` — hero display

Body measure 65–75ch for prose. Data columns, queue tables and settings panels run
denser. Line-height 1.5 body, 1.2 headings.

All-caps is reserved for mono labels (`SERIES`, `EPISODES`, `MISSING`, tab labels) with
tracking `0.08–0.15em`. Never all-caps body copy.

## Layout

### Shell

```
┌─────────────────────────────────────────────────────────────┐
│  sidebar (280px / 96px collapsed)  │  main viewport         │
│                                    │  ┌─ glass header ────┐ │
│  • glass-heavy, blur 24px          │  │ PageHeader slot   │ │
│  • sliding highlight (Lucian #040) │  │ health · speed    │ │
│  • halftone bleed on active item   │  └───────────────────┘ │
│  • labels fade in staggered when   │  ┌─ view container ──┐ │
│    expanded                        │  │ route content     │ │
│                                    │  │                   │ │
│                                    │  └───────────────────┘ │
└─────────────────────────────────────────────────────────────┘
```

- Sidebar: `--cui-sidebar-width` 280 px, collapsed 96 px, full viewport height.
- Header: `--cui-header-height` 72 px, `--cui-glass-heavy`.
- Page padding: `--cui-screen-margin` 5vw.
- Row spacing: `--cui-row-spacing` 64px on marketing-style pages, 16–24px on Operate.

### Grids

- Dashboard: 70/30 split, column A scrolls independently; on ≤1024px collapses to one
  column, A first.
- Library / Downloads / Discover: single scroll column with filter bar pinned inside the
  view container.
- Settings: mobile tabs component on narrow viewports, desktop tab strip portalled into
  the shell header through the `pageHeader` store.

### Responsive

Structural only — collapse sidebar to drawer, reflow grid, responsive tables. Never fluid
typography. Touch targets ≥44px; comfortable 56px where density allows.

## Elevation & Depth

Declare elevation **once**, as either a border or a shadow, not both. The glass border is
the default; add a shadow only when the surface needs to float above another glass layer
(modals, menus, toasts).

| Token | Use |
|---|---|
| `--cui-shadow-glass` | Cards, bento panels. |
| `--cui-shadow-glass-hover` | Hovered card. |
| `--cui-glow-primary` | Subtle cyan halo behind focusable chrome. |
| `--cui-glow-primary-strong` | Live / active element. |

Corners: **0 px** on structural chrome (sidebar, header, modal shell, toast terminal,
setup panel, media card frame), **8–12 px** on small controls (toggle thumbs, chips,
menu items, input fields).

## Shapes

- Structural surfaces: sharp corners. The clip-path bevel on `glass-panel` is permitted
  where a panel stands alone.
- Pills: small controls only (badges, tab thumbs, filter chips). Never a whole card.
- Progress rings: reserved for the dashboard coverage meter and the setup wizard step
  indicator. Not a generic loading signal — use skeleton shimmer or the orbit spinner
  (Lucian #080) instead.

### Halftone texture

The polka-dot mask replaces flat tints on large surfaces. Apply with:

```css
background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
background-size: 8px 8px;
opacity: 0.025;
pointer-events: none;
mask-image: linear-gradient(to left, black 0%, transparent 70%);
```

- Default hue `--cui-primary`; swap to `--cui-secondary` on success surfaces,
  `--cui-accent` on media/library.
- Always masked to one edge. Never a full-field grid.
- Opacity band 0.02–0.04; hover boost to 0.08 max.
- Apply to: sidebar trailing edge, active nav item `:after`, modal hero, empty states,
  bento card backgrounds, toast bleed. Never to inputs, text, or icons.

## Components

### PageHeader

One type-safe slot for the shell header, set by each route through the `pageHeader`
store. Two shapes: `{kind: 'title', icon, title, accent?, backHref?}` and
`{kind: 'tabs', tabs, active, onSelect}`. Replaces the six-route `innerHTML` pattern.
Tabs carry the Lucian #416 jelly thumb (leading 0.62s / trailing 0.38s,
`cubic-bezier(0.3, 1.25, 0.45, 1)`).

### Sidebar nav (Lucian #040)

Sliding highlight behind nav items with the same spring curve as the tab thumb. Active
item: cyan text glow, cyan icon, translucent cyan gradient fill, halftone `:after`
masked to right edge. Connector on left edge: 3 px gradient + outer glow.

### Toggle / segmented tab (Lucian #416)

Used on Discover filter bar and Settings header. Absolute-positioned thumb behind
buttons; forward direction leads with the leading edge, back direction reverses the
timing. Active text uses cyan glow.

### Stats odometer (Lucian #426)

Library stats strip. Digit columns with tabular-nums mono, hairline separators. Roll on
mount and on hover (debounced 900 ms). `prefers-reduced-motion` skips to final state.

### Search spinner (Lucian #080)

Orbit planets + breathing core. Driven by real search state (`search.state.sources`),
not a fake timer. Orbits collapse into the core on done.

### Context menu (Lucian #038 bloom)

`animation: ctx-bloom 0.35s cubic-bezier(.34, 1.45, .64, 1)` from the cursor-origin
corner. Viewport-clamped, edge-flipped. Glass-heavy fill, `--cui-glass-border`, no hard
shadow.

### Setup wizard (Lucian #042)

One continuous gradient line behind the step dots, `scaleX(--p)` fill. Current dot scales
1.08 with outer glow ring. Completed dots turn green with an SVG check that draws in via
`stroke-dashoffset`. Completed steps are clickable.

### Toast terminal

`--cui-glass-heavy` fill, full border tinted by severity (no one-sided bar — craft-floor
refused it), masked halftone bleed from the left edge in the severity hue.

### Media card

Glass border unifies the three implementations; hover reveals a masked halftone bleed at
0.06 opacity from the bottom edge.

### Modal

core-ui `Modal` is the shell: `--cui-glass-heavy`, `backdrop-filter: blur(24px)`,
halftone hero via `:after`. Consumers pass per-source `accent`; no competing chrome.

## Motion

| Token | Duration | Use |
|---|---|---|
| `--cui-duration-instant` | 80 ms | Button press feedback. |
| `--cui-duration-fast` | 150 ms | Color, opacity. |
| `--cui-duration-base` | 250 ms | Most transitions. |
| `--cui-duration-slow` | 350 ms | Slide, width. |
| `--cui-duration-glacial` | 500 ms | Full-screen fades. |
| `--cui-ease-standard` | `cubic-bezier(.4, 0, .2, 1)` | Default. |
| `--cui-ease-emphasized` | `cubic-bezier(.16, 1, .3, 1)` | Entry, hero lift. |
| `--cui-ease-netflix` | `cubic-bezier(.25, .46, .45, .94)` | Slide-in panels. |
| Spring (Lucian) | `cubic-bezier(.34, 1.45, .64, 1)` | Tab thumb, highlight slide, wizard dot. |

Motion conveys state. One authored moment per surface, not scattered effects. No
orchestrated page-load sequences on Operate screens — the product loads into a task.

`prefers-reduced-motion: reduce` collapses every duration to `0.01 ms` in tokens.css
and disables `@keyframes`. New components must not bypass it.

## Do's and Don'ts

### Do

- Read every color from a `--cui-*` token; tinted variants through `color-mix`.
- Route page chrome through the `pageHeader` store, never through `innerHTML` on
  `#header-dynamic-content`.
- Apply halftone texture masked to one edge on large flat surfaces.
- Keep corners sharp on structural chrome; tight radius on small controls.
- Name failures: every error states what broke and what to do next.
- Respect the text ladder: `--cui-text-primary` → `--cui-text-secondary` →
  `--cui-text-tertiary` → `--cui-text-disabled`. Never invent a grey.

### Don't

- Add a light theme, a theme toggle, or any `[data-theme="light"]` rule.
- Use `rgba(0, 243, 255, …)` literals; use `color-mix(in srgb, var(--cui-primary) …)`.
- Use a one-sided left border as a severity marker (craft-floor refused it); tint the
  full border.
- Put a kicker / eyebrow label above a heading; the heading carries its own weight.
- Decorate with glass or blur — use them as a specific structural effect.
- Use sparkle / progress-ring / soft-shadow rounded-rect as a stand-in for content.
- Use a system face (Impact, Arial Black) as the display voice; Outfit and Neotriad are
  the sourced faces.
- Add an orchestrated page-load animation on Operate surfaces.

## Platform notes

- Dark-only; no light mode branch anywhere.
- Keyboard-first: focus ring is `2px solid var(--cui-primary)`, `outline-offset: 2px`.
- TV mode (`html.tv-mode`) widens the focus ring to 4 px / 8 px offset with an 8 px
  outer glow for sofa-distance legibility.
- Print stylesheet is not shipped.
