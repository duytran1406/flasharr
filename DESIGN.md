---
version: alpha
name: Flasharr Obsidian
description: Dark-only v3 interface combining Flasharr main branch core-ui visuals with Lucian UX/UI interactions.
omitted:
  - components
colors:
  primary: "#00f3ff"
  on-primary: "#041012"
  secondary: "#00ffa3"
  aurora: "#7000ff"
  accent: "#a78bfa"
  gold: "#ffb700"
  success: "#2ee6a6"
  warning: "#ffbf54"
  danger: "#ff8792"
  info: "#85c6ff"
  surface-0: "#010203"
  surface-1: "#050810"
  surface-2: "#0a0c12"
  surface-3: "#0e1018"
  glass: "#080a0fcc"
  glass-heavy: "#040508f2"
  glass-border: "#ffffff14"
  line: "#2a3644"
  line-strong: "#3a4a5c"
  input-bg: "#0b0e14"
  input-border: "#5d7389"
  text-primary: "#e2e8f0"
  text-secondary: "#94a3b8"
  text-tertiary: "#8798ae"
typography:
  heading:
    fontFamily: Outfit
    fontSize: 1.5rem
  display:
    fontFamily: Neotriad
    fontSize: 1.5rem
  body:
    fontFamily: Inter
    fontSize: 1rem
  body-sm:
    fontFamily: Inter
    fontSize: 0.875rem
  caption:
    fontFamily: Inter
    fontSize: 0.75rem
  mono:
    fontFamily: JetBrains Mono
    fontSize: 0.875rem
rounded:
  surface: 0px
  control: 10px
  control-inner: 8px
  sm: 4px
  md: 4px
  lg: 8px
  xl: 12px
  full: 9999px
spacing:
  xxs: 4px
  xs: 8px
  sm: 12px
  md: 16px
  lg: 24px
  xl: 32px
  xxl: 48px
---

# Design

<!-- impeccable:design-map -->

**Flasharr Obsidian** is the dark-only design language for desktop and mobile.
The visual baseline is `origin/main:core-ui` (`b535d0c`): four dark surfaces,
glass edges and the Neotriad wordmark. Main’s Discover filter bar supplies the
shared control language: recessed segments, rounded controls and cyan selected fills.
At ≥1280px, keep main's 280px rail (96px collapsed) and 72px minimum header.
Use compact dimensions below 1280px, opaque fields and high-contrast labels.
The [shared tokens](core-ui/styles/tokens.css) are authoritative; this map
mirrors a subset.

**Lucian UX/UI** sets how controls respond. Use its timing and state feedback
with Flasharr's palette, fonts and Lucide icons. `--ux-accent` maps to cyan
`--cui-primary`, not violet `--cui-accent`. See the [design record](.impeccable/design-full.md)
for the differences from main.

Don't:
- Add a light theme, a theme toggle, or any `[data-theme="light"]` rule.
- Use `rgba(0, 243, 255, …)` literals; use `color-mix(in srgb, var(--cui-primary) …)`.
- Use a one-sided left border as a severity marker; tint the row or add an icon.
- Put a kicker / eyebrow label above a heading; the heading carries its own weight.
- Stack translucent panels or nest cards. Keep operational data on a solid surface.
- Reintroduce the orbit spinner, decorative loops or page-load choreography.
- Force all caps outside the main-parity filter/card components. Preserve main’s exact casing there; use sentence case elsewhere.
- Use display type on unrelated controls. Filter/media-card typography follows mounted main exactly, including mono filter segments.

Do:
- Use `--cui-*` tokens and `color-mix` for tints. Put the heavy glass rail and
  lighter glass header over one static backdrop. Blur both by 24px on desktop.
  Give standalone tasks one glass surface with a fine top edge.
- Route page chrome through the `pageHeader` store, never through `innerHTML` on
  `#header-dynamic-content`.
- Keep one visible h1 per route. Align status and counts with the heading. Give
  one action priority per task; don't add one just to fill the header.
- Keep shell edges sharp. Use the monotonic radius ladder: `0px` structural surfaces, `4px` status `Badge`, `6px` metadata/filter `Tag`, `8px` `MediaCard` / inner segments / `Modal`, `10px` controls (`Button`, `FilterPill`, `SegmentedControl` tracks), `9999px` `Switch`.
  Use the unified `@media-set/core-ui` `MediaCard` (via `TmdbMediaCard` / `LibraryMediaCard` adapters) across Discover, Library grid/list, Related, Recently Added and Collection with `8px` corners and hover/focus cyan border/glow parity matching `.toggle-btn` (`--cui-border-accent-hover`, `--cui-control-glow`). The 4px lifecycle strip applies to movies and series; truthful coverage counts are separate.
  Keep **3-layer tokens** (`core-ui/styles/primitives.css` → `core-ui/styles/tokens.css` → `@media-set/core-ui` components). `--ux-*` is strictly a feature-level compatibility bridge and is forbidden inside `core-ui/` and `app.css`; never use `--ux-ink` as a background.
  Distinguish **`Badge`** (`4px`, non-removable, semantic tone triad, status/source/count only) from **`Tag`** (`6px`, neutral obsidian surface, metadata/codec/HDR/language or removable filter picks).
  Buttons, sidebar selection, FilterPills, and SegmentedControl share the same `--cui-control-*` fill, edge, and glow tokens. No bevels on badges or dot patterns on controls/toasts. Standalone panels retain 8px cuts; modals support `surface="flat"` and mobile `presentation="sheet"` with built-in 44px close headers and stacked Escape/focus management (`modalStack`).
- Use JetBrains Mono for measurements, identifiers and main-parity filter segments. Align
  changing numbers with tabular figures.
- Animate the control that changed. Keep focus visible, support touch and keyboard,
  and preserve state when motion is reduced. See [interaction timings](docs/DESIGN_LANGUAGE.md#3-typography-and-motion).
- Name failures: every error states what broke and what to do next.
- Use `--cui-text-primary` for titles and values, `--cui-text-secondary` for
  explanations and `--cui-text-tertiary` for supporting details.

Map: docs/DESIGN_LANGUAGE.md
Map: core-ui/styles/tokens.css
Full: .impeccable/design-full.md (read a section when you need its detail)


## Smart Search modal

Smart Search uses one flat Obsidian dialog (960px maximum) with a plain title/scope
header. While waiting for the first release, two tilted orbits wrap the Lucian
#385 dotted globe against the #330 starfield. Decorative motion stops after five
seconds and respects reduced motion. The first release replaces the artwork
immediately; remaining sources update the list in place. No completion hold.
Results use source filters, compact release facts, one verdict,
Details/Grab, ranking reasons on demand. TV keeps canonical episode coverage,
unknown totals and unverified-pack warnings explicit. Source counts are labeled
for the entire search. Preserve provider forms. Only show an empty search once it finishes.

Build status: source/tests checked before deployment; visual review belongs to the
user on the deployed frontend. No browser/performance sign-off claimed.
