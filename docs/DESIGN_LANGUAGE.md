# Flasharr Design Language

A unified visual system for Flasharr: **glass surfaces + halftone polka dots + cyber sci-fi**.
Apply to every new component and to revisions of existing ones. The `--cui-*` tokens in
`core-ui/styles/tokens.css` are the source of truth; this document describes *how* to
combine them.

## 1. Surfaces — layered glass

Every screen is a stack of glass pan at different densities.

| Layer | Token | Use |
|---|---|---|
| Page | `--cui-surface-0` `#010203` | App background, never painted over |
| Rail / sidebar | `--cui-glass-heavy` `#040508f2` + `backdrop-filter: blur(24px)` | Persistent chrome |
| Cards, modals, menus | `--cui-glass` `#080a0fcc` + `backdrop-filter: blur(12px)` | Lifted interactive containers |
| Inputs, chips | `--cui-input-bg` `#0000004d` | Flat recessed fields |
| Hover | `--cui-surface-hover` `#ffffff0a` | Hover fill only |

Border: `1px solid var(--cui-glass-border)` (`#ffffff14`), active `--cui-glass-border-active`
(`#00f3ff80`). Corners are **sharp** on structural chrome (sidebar, header, modals) and
**tight 8–12 px** on small controls (toggle thumbs, chips, menu items).

Shadow: `var(--cui-shadow-glass)`. Active glow: `var(--cui-glow-primary)`.

## 2. Halftone polka-dot texture

Dots replace flat tints on large surfaces. Never use a solid colour where dots will do.

```css
background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
background-size: 8px 8px;
opacity: 0.025;
pointer-events: none;
mask-image: linear-gradient(to left, black 0%, transparent 70%);
-webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
```

Rules:

- Dots use `--cui-primary` (`#00f3ff`) by default; swap to `--cui-secondary` (`#00ffa3`)
  on success states, `--cui-accent` (`#7000ff`) on media/library surfaces.
- Always masked — dots fade out toward one edge, never a solid grid.
- Opacity stays in the `0.02–0.04` band. Hover/active boosts to `0.08` max.
- Apply to: sidebar trailing edge, active nav item (`:after`), modal hero, empty states,
  bento card backgrounds, chart plot areas. Never to inputs, text, or icons.

## 3. Cyber sci-fi — typography and motion

- **Headings**: `Outfit`, letter-spacing `-0.02em`, weight 700–900. Brand uses
  `linear-gradient(135deg, #fff, var(--cui-primary))` + `background-clip: text`.
- **Body / UI**: `Inter`, 400–700.
- **Mono / labels / counters**: `JetBrains Mono`. Use for badges, tab labels, stats,
  counters, step labels. Letter-spacing `0.08–0.15em`, uppercase.
- **Display**: `Neotriad` for large hero numbers only (landing / setup welcome).

Motion tokens — always reference these, never invent:

| Token | Duration | Use |
|---|---|---|
| `--cui-duration-fast` | 150 ms | Colour, opacity |
| `--cui-duration-base` | 250 ms | Most transitions |
| `--cui-duration-slow` | 350 ms | Slide / width |
| `--cui-duration-glacial` | 500 ms | Full-screen fades |
| `--cui-ease-standard` | `cubic-bezier(.4,0,.2,1)` | Default |
| `--cui-ease-emphasized` | `cubic-bezier(.16,1,.3,1)` | Entry / hero |
| `--cui-ease-netflix` | `cubic-bezier(.25,.46,.45,.94)` | Slide-in panels |
| Spring (Lucian) | `cubic-bezier(.34,1.45,.64,1)` | Tabs, thumb, highlight slide |

Reduce-motion: `prefers-reduced-motion: reduce` collapses all durations to `0.01 ms`
(tokens.css) and disables `@keyframes`. New components must not bypass it.

## 4. Accent grammar

- **Primary action / focus**: `--cui-primary` `#00f3ff`. Text glow: `text-shadow: 0 0 8px rgba(0,243,255,0.5)`.
- **Success / complete**: `--cui-secondary` `#00ffa3`.
- **Accent / tertiary brand**: `--cui-accent` `#7000ff` — media cards, elite scores.
- **Gold / premium**: `--cui-gold` `#ffb700`.
- **Danger**: `--cui-danger` `#ff5252`, never on non-destructive UI.

Text hierarchy: `--cui-text-primary` → `--cui-text-secondary` → `--cui-text-tertiary` →
`--cui-text-disabled`. Never invent a grey.

## 5. Component patterns

### Toggle / segmented tab (Lucian #416 motion)
Absolute-positioned thumb behind buttons, `transition-duration` of leading edge `0.62 s`,
trailing edge `0.38 s` (forward; reversed when going back). Curve
`cubic-bezier(.3,1.25,.45,1)`. Active text uses cyan glow; thumb uses
`rgba(0,243,255,0.14)` + inset `1px` top highlight. Components using this pattern:
`DiscoverFilterBar.svelte` (`.media-toggle`), `settings/+page.svelte` (header tabs).

### Sidebar highlight (Lucian #040 + glass active)
Sliding highlight behind nav items, same spring curve as the toggle thumb. Active item:
cyan text glow, cyan icon, translucent cyan gradient fill, halftone `:after` masked to
right edge. Connector on left edge: `3 px` gradient + outer glow.

### Stats odometer (Lucian #426)
Digit columns with tabular-nums mono, hairline separators. Roll on mount and on hover
(debounced 900 ms). `prefers-reduced-motion` skips to final state.

### Search spinner (Lucian #080)
Orbit planets + breathing core. Driven by real search state (`search.state.sources`),
not a fake timer. Orbits collapse into the core on done.

### Context menu (Lucian #038 bloom)
`animation: ctx-bloom 0.35s cubic-bezier(.34,1.45,.64,1)` from the cursor-origin corner.
Viewport-clamped, edge-flipped. Glass-heavy fill, `--cui-glass-border`, no hard shadow.

### Setup wizard (Lucian #042 progress)
One continuous gradient line behind the step dots, `scaleX(--p)` fill. Current dot
scales `1.08` with outer glow ring. Completed dots turn green with an SVG check
that draws in via `stroke-dashoffset`. Completed steps are clickable.

## 6. Layout grid

- Sidebar `--cui-sidebar-width` 280 px, collapsed `--cui-sidebar-collapsed-width` 96 px.
- Header `--cui-header-height` 72 px.
- Page padding `--cui-screen-margin` 5 vw.
- Row spacing `--cui-row-spacing` 64 px.
- Touch target `--cui-touch-min` 44 px, comfortable 56 px.
- Bento cards (dashboard): 12-column grid, gap `--cui-space-md`.

## 7. Revision checklist

For every component being brought onto the language:

- [ ] Surfaces use a `--cui-glass*` token, never `#rrggbb`.
- [ ] Border uses `--cui-glass-border` (active variant on focus/selected).
- [ ] Large flat areas have a halftone dot overlay, masked to one edge.
- [ ] Text colours come from the `--cui-text-*` ladder.
- [ ] Motion references a `--cui-duration-*` and `--cui-ease-*` token.
- [ ] Toggle/segmented controls use the jelly thumb timing.
- [ ] `prefers-reduced-motion` does not break the feature.
- [ ] No `outline` override on focus; focus uses `--cui-primary` ring.
- [ ] No light-theme rules — the app is dark-only.

## 8. Status

Full-app rollout completed 2026-11-24. `DESIGN.md` at the repo root is the authoritative
contract (impeccable schema); this file stays as the applied how-to. All surfaces read
from `--cui-*` tokens; remaining literals are depth shadows and image scrim gradients.

Components already on the language (revise only for regression):

- `AppSidebar.svelte` (sidebar + highlight + halftone active)
- `DiscoverFilterBar.svelte` `.media-toggle` (jelly thumb)
- `settings/+page.svelte` header tabs (jelly thumb)
- `LibraryStatsStrip.svelte` (odometer)
- `SmartSearchModal.svelte` loading state (orbit spinner)
- `DownloadsContextMenus.svelte` (bloom + glass)
- `SetupProgressTracker.svelte` + `setup/+page.svelte` (progress line + pane slide)
- `Toasts.svelte` (glass-heavy, severity border tint, masked halftone bleed)
- `dashboard/*` (9 cards: dot grids recolored to `--cui-primary`, accents tokenized)
- `routes/+page.svelte` (card accents + trending icon on palette tokens)
- `calendar/*` (glass borders, `--cui-secondary` aired states)
- `smart-grab/`, `add-download/`, `fshare/`, `torbox/`, `torrents/`, `library/` modal bodies
- `MediaCard.svelte` + `cards/MediaCard.svelte` (tokens, glass border, halftone hover reveal)
- `StatusChecker.svelte` (terminal aesthetic rebuilt on `--cui-primary`/`--cui-glass-heavy`)
- `cards/SkeletonCard.svelte` (surface fallbacks)
- `core-ui/styles/glass.css` + `media-card.css` (glow/dot literals → tokens)

### Structural refactor

- `lib/stores/pageHeader.svelte.ts` + `lib/components/layout/PageHeader.svelte` — one
  type-safe shell header slot; replaces six `innerHTML` writes on
  `#header-dynamic-content` (dashboard, calendar, library, series detail, settings,
  layout cleanup).
- `+layout.svelte` clears the header through the store on `beforeNavigate`.

Follow-up work (design decisions, not token debt):

- Consolidate the three MediaCard implementations (`media-card/*` rewrite is built but
  unused; repointing imports needs prop mapping).
- `arr/*` tables already comply — regression-only.
