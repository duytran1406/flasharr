# Flasharr Obsidian — full design record

<!-- impeccable:design-schema 1 -->

[DESIGN.md](../DESIGN.md) defines the visual contract. The
[implementation guide](../docs/DESIGN_LANGUAGE.md) sets the target behavior and layout.
Use the current shared styles and components to check what ships.

## Why Obsidian

Flasharr's `core-ui` on `origin/main` (`b535d0c`) supplies the visual baseline.
Lucian UX/UI supplies the interaction patterns. The two meet at the control:
a selected route uses Flasharr's cyan on glass and Lucian's moving marker.
No new palette or parallel component library is needed.

| Source | Kept from main | V3 adaptation |
|---|---|---|
| [Tokens](../core-ui/styles/tokens.css) | Four surfaces, cyan, mint, gold, primary and secondary text, spacing scale | Brighter tertiary text and status colors, opaque fields and a distinct field border. Main's violet `--cui-accent` becomes ambient `--cui-aurora`; v3 reserves the lighter accent for media. |
| [Glass](../core-ui/styles/glass.css) | Both glass fills, glass edge and shadow, diagonal cuts | Heavy glass rail, lighter header and standalone tasks. Native bevels preserve focus and popup overflow. |
| [Backdrop](../core-ui/styles/aurora.css) | Cyan, violet and mint light, dot grid | One static backdrop at 768px and up. A faint dot mask on standalone panels; no drifting light. |
| [Type](../core-ui/styles/fonts.css) | Neotriad, Outfit, Inter and JetBrains Mono font roles | Local Neotriad for the brand only. Sentence-case UI labels and tabular measurements. |
| Shell | Sharp structural edges, desktop rail widths and header height | Compact sizing below 1280px and responsive page margins instead of `5vw`. Control and poster corners use separate radii. |

Artwork anchors the dashboard and title pages. In queues, search results and
settings, compare rows by aligned labels, values and dividers, not nested panels.

## Colors

Use the shared tokens above. For a tint without a state token, use
`color-mix(in srgb, var(--cui-primary) 12%, transparent)` with the appropriate hue.

### Surface ramp (one cool hue, four steps)

| Token | Value | Role |
|---|---|---|
| `--cui-surface-0` | `#010203` | Stage behind chrome, artwork and content. |
| `--cui-surface-1` | `#050810` | Solid panel bases, drawer interiors. |
| `--cui-surface-2` | `#0a0c12` | Chips and poster fallback. Use `--cui-input-bg` for fields. |
| `--cui-surface-3` | `#0e1018` | Raised details. Use state fills for selection. |
| `--cui-surface-hover` | `#ffffff0a` | Hover fill only. |
| `--cui-surface-active` | primary 10% | Pressed fill. |
| `--cui-surface-focus` | primary 8% | Keyboard focus fill. |
| `--cui-surface-selected` | primary 12% | Selected rows/items. |

On the lightest solid surface (`--cui-surface-3`), the three text levels measure
15.40:1, 7.41:1 and 6.45:1. `--cui-on-primary` on solid cyan measures 14.03:1.
Verify text over images and tinted states separately.

### Lines

| Token | Value | Role |
|---|---|---|
| `--cui-line` | `#2a3644` | Structural 1px borders, dividers. |
| `--cui-line-strong` | `#3a4a5c` | Strong boundaries, including dialogs. |
| `--cui-glass-border` | `#ffffff14` | Rail and header seams. |
| `--cui-glass-border-active` | primary 50% | Standalone panel top edge, active poster frame. |
| `--cui-input-border` | `#5d7389` | Field edge: 3.94:1 against `--cui-input-bg`, 3.65:1 against `--cui-input-bg-heavy`. |
| `--cui-input-focus` | primary | Focused field edge. |

### Accent grammar

- `--cui-primary` `#00f3ff` — primary action text and outline on dark steel, focus
  and the checked `.cui-switch` track. On solid cyan, use `--cui-on-primary`
  `#041012`, never white (1.4:1 fails).
- `--cui-secondary` `#00ffa3` — mint light and enabled setup provider switches.
  Use `--cui-success` `#2ee6a6` for finished, online or imported states.
- `--cui-aurora` `#7000ff` — ambient violet, not text.
- `--cui-accent` `#a78bfa` — media surfaces, elite scores, season highlight.
- `--cui-gold` `#ffb700` — premium.
- `--cui-warning` `#ffbf54`, `--cui-danger` `#ff8792`, `--cui-info` `#85c6ff`.
- Status pairs color with icon or text; color never alone (1.4.1).

## Typography

| Role | Family | Weight | Tracking | Where |
|---|---|---|---|---|
| Wordmark | **Neotriad** | 400 | normal | Flasharr logo lockup only |
| Headings | **Outfit** | 700 | `-0.02em` | h1–h4, page titles |
| Body / UI | **Inter** | 400–600 | normal | Body, fields, 14px UI |
| Data | **JetBrains Mono** | 400–500 | normal | Measurements, identifiers; `tabular-nums` for changing values |

Use Outfit for display titles. Keep interface labels in sentence case.

Scale (fixed rem): xs 12 · sm 14 · base 16 · lg 18 · xl 20 · 2xl 24 · 3xl 32 ·
4xl 40. Line-height: headings 1.2, body 1.5, wrapping text ≥1.4.

## Layout

### Shell

- Desktop (≥1280px): 280px rail, 96px collapsed; 72px minimum header height
  and 24px backdrop blur on both rail and header.
  See the [responsive layout](../docs/DESIGN_LANGUAGE.md#6-layout-grid) for tokens.
- Page padding: `--cui-screen-margin` 32px ≥1280 / 24px 768–1279 / 16px below.
- Section gap: `--cui-row-spacing` 32px; within-group gaps at most half.
- Controls: `--cui-control-height` 40px (44px coarse); rows 56px; touch 44px.

### Grids

- Dashboard: place desktop artwork and schedule in a 70:30 grid. Keep only the
  centered slide interactive; the angled side slides are inert. Stack at ≤1080px.
- Discover and Library: five poster columns at 1440px, with captions over the
  bottom of the artwork. Align the toolbar with the results here and in Downloads.
- Settings: the `pageHeader` store supplies tabs to the desktop header. Mobile
  renders its own horizontal tab strip.

### Page anatomy

Use one visible h1. The desktop `PageHeader` renders it unless the page owns
the title, as on detail pages and Smart Search. On mobile, the compact header
uses the same distinction. Don't repeat a page title above the content.

## Elevation & Depth

The rail uses `--cui-glass-heavy` (`#040508f2`); the header uses `--cui-glass`
(`#080a0fcc`). Standalone `.glass-panel` and `.bento-card` surfaces pair the
lighter glass with a static dot mask, a fine top edge and `--cui-shadow-glass`.
Use `--cui-glow-primary` for an active step, never instead of focus. Floating
sheets use `--cui-shadow-overlay`. Keep data on a solid base.

## Shapes

Structural chrome: sharp. Controls `--cui-radius-control` 10px; inner segments 8px. Posters
use the unified `@media-set/core-ui` `MediaCard` (`8px` `--cui-control-radius-inner` corners with `--cui-border-accent-hover` + `--cui-control-glow` hover/focus parity matching `.toggle-btn`); status `Badge` uses `4px` (`--cui-radius-badge`, non-removable, semantic tone triad, no bevel) and metadata/filter `Tag` uses `6px` (`--cui-radius-tag`, neutral obsidian surface). Reserve fully round ends for switch tracks and other
small elements. With `corner-shape: bevel`, use 8px cuts on standalone panels
only, 12px opposing cuts on dialogs. Buttons use main’s rounded filter-control family. Otherwise use square panels,
regular controls and 8px rounded dialogs. Never clip the focus outline.

## Motion and components

Follow [interaction timings](../docs/DESIGN_LANGUAGE.md#3-typography-and-motion)
and [component patterns](../docs/DESIGN_LANGUAGE.md#5-component-patterns).
Use [shared controls](../core-ui/src/lib/components) or the [native control classes](../frontend/src/app.css):
`.cui-button`, `.cui-icon-button`, `.cui-field`, `.cui-tabs`, `.cui-menu`,
`.cui-switch` and `.cui-status`.
`--ux-ease` and `--ux-spring` map to `--cui-ease-out` and `--cui-ease-spring`.
These curves follow Lucian. Component-specific timings are documented separately.

## Sources

- Compare the [main baseline](https://github.com/duytran1406/flasharr/tree/b535d0c88ea44237087ec70ff99e002321d471d5/core-ui/styles)
  with the [current styles](../core-ui/styles). Use the current shared tokens in new code.
- The [Lucian UX/UI Prompt](https://lucianlabs.dev/uxui-prompt/) examples are interaction
  references: [rail](https://lucianlabs.dev/uxui-prompt/#417),
  [tabs](https://lucianlabs.dev/uxui-prompt/#416), [context menu](https://lucianlabs.dev/uxui-prompt/#038)
  and [switch](https://lucianlabs.dev/uxui-prompt/#433). Keep the MIT attribution in each port.

## Platform notes

- Dark only. Check text contrast over actual artwork and glass, not only solid swatches.
- The default focus ring is `2px solid var(--cui-primary)` with a 2px offset. A composite
  field may indicate focus on its wrapper. Keep it visible in forced colors.
- Preserve keyboard and touch access and the final state under `prefers-reduced-motion`.

## Main filter-bar control language

Main’s mounted DiscoverFilterBar (`origin/main@b535d0c`) is the authority for
control materials and states. Use 10px rounded neutral controls, 8px inner
segments, recessed tracks, cyan 14%→6% selection gradients and a fine cyan edge.
Share `--cui-control-*` across filters, sidebar selection, header/Settings tabs
and buttons. The animated segment/route plate retains Lucian #416/#417 motion;
no independent underline, rail/dots or bevelled-button vocabulary. Structural
shell/panel geometry remains unchanged. Filter bars and mounted media cards follow main’s exact fonts, weights, sizes, tracking, casing, scrims and hover styling; do not replace these with generic body-font controls. Use the unified `@media-set/core-ui` `MediaCard` (via `TmdbMediaCard` / `LibraryMediaCard` adapters) with `8px` corners and cyan hover glow parity across Discover, Library grid/list, Related, Recently Added and Collection. Badges are `4px` rounded status/source/count signals; Tags are `6px` rounded metadata/filter chips. Keep 3-layer tokens (`core-ui/styles/primitives.css` → `core-ui/styles/tokens.css` → `@media-set/core-ui`). Preserve the 4px lifecycle strip for movie/TV and separate series coverage. Preserve accessible contrast/focus, 44px coarse-pointer targets, native dialogs (`surface="flat"`, `presentation="sheet"`), reduced motion and truthful V3 status. Publisher/Region remain first-class filters.
