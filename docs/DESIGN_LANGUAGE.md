# Flasharr Design Language — Obsidian

[Flasharr Obsidian](../DESIGN.md) combines the visuals of `origin/main:core-ui`
(`b535d0c`) with [Lucian UX/UI](https://lucianlabs.dev/uxui-prompt/) interactions.
Use the v3 [tokens](../core-ui/styles/tokens.css), [components](../core-ui/src/lib/components)
and [native controls](../frontend/src/app.css) on desktop and mobile. This guide
sets design targets, not a claim that every route implements them. Current
values live in the shared styles and the linked components.

## 1. Surfaces

At 768px and above, [one static backdrop](../core-ui/styles/aurora.css) paints a
24px dot grid and soft cyan, violet and mint light behind the shell or sign-in.
Use [glass](../core-ui/styles/glass.css) to separate navigation or a standalone
task from that background. Keep fields opaque and data on a solid base.

| Layer | Token | Use |
|---|---|---|
| Stage | `--cui-surface-0` `#010203` | Background behind chrome and content |
| Rail | `--cui-glass-heavy` `#040508f2` | Desktop sidebar, 24px backdrop blur |
| Header | `--cui-glass` `#080a0fcc` | Desktop header, 24px backdrop blur |
| Standalone panels | `--cui-glass` | `.glass-panel` and `.bento-card`: static dot mask and thin top edge |
| Solid panels | `--cui-surface-1` `#050810` | Data and drawer interiors |
| Fields | `--cui-input-bg` or `--cui-input-bg-heavy` | Editable controls |
| Tags | `--cui-surface-2` `#0a0c12` | Chips, poster fallback |
| Elevated chips | `--cui-surface-3` `#0e1018` | Raised details |
| Hover | `--cui-surface-hover` | Hover fill only |
| Selection | `--cui-surface-selected` | Active route or selected item |

Border: `1px solid var(--cui-line)` (`#2a3644`), strong `--cui-line-strong`
(`#3a4a5c`), field edges `--cui-input-border` (`#5d7389`, ≥3:1 against the
field background per WCAG 1.4.11). Corners are **sharp** on structural chrome
(sidebar, header, page sections), **10px** on controls/tracks (`--cui-radius-control`),
**8px** on inner segments. Mounted media cards share the square media-card-v3 poster renderer across Discover, Library grid, Related, Recently Added and Collection, with a persistent 4px lifecycle strip and separate series coverage. Main’s Discover
filter bar defines controls throughout the app: neutral translucent fills,
recessed segmented tracks, fine edges and cyan selected gradients. Buttons do
not use bevels, dot patterns or scanning decoration. Standalone panels retain
8px cuts; dialogs retain opposing 12px cuts with an 8px fallback. Never clip
focus or popups.

Use `--cui-shadow-glass` for glass surfaces and `--cui-shadow-overlay` for
floating sheets. A selected step can use `--cui-glow-primary`; focus still
requires a solid 2px outline. Use a single layer of glass, not a card per row.

## 2. Cinematic artwork

Fill each dashboard slide with artwork and reserve full-page backdrops for title
details. Put a `--cui-surface-0` scrim under text and check body contrast against
bright frames (≥4.5:1). With missing artwork, keep the title and controls
readable on the dark base. Don't repeat the backdrop inside cards.

## 3. Typography and motion

| Role | Family | Weight | Tracking | Where |
|---|---|---|---|---|
| Wordmark | **Neotriad** | 400 | normal | Flasharr logo lockup only |
| Headings | **Outfit** | 700 | `-0.02em` | h1–h4, page titles |
| Body / UI | **Inter** | 400–600 | normal | Body copy, form fields, 14px UI |
| Data | **JetBrains Mono** | 400–500 | normal | Measurements, identifiers; `tabular-nums` for changing values |

Sentence case for UI labels. Preserve titles, units and acronyms. One h1 per route.

Scale (rem at a 16px root): `--cui-text-xs` 12px helpers · `--cui-text-sm`
14px UI · `--cui-text-base` 16px · `--cui-text-lg` 18px · `--cui-text-xl` 20px
section titles · `--cui-text-2xl` 24px h1 · `--cui-text-3xl` 32px ·
`--cui-text-4xl` 40px. The [movie and TV stage](../frontend/src/lib/components/media/title-stage.css)
is a display exception: 450px minimum desktop height with an Outfit 800 title
at `clamp(2rem, 4vw, 3.5rem)` (32–56px).

Use Lucian's `--ux-ease` (`--cui-ease-out`) for settling and `--ux-spring`
(`--cui-ease-spring`) for a small rebound. Move the control that changed,
not its neighbors. A second input should redirect the interaction immediately.
Use these duration tokens unless a port has its own timing:

| Token | Duration | Use |
|---|---|---|
| `--cui-duration-instant` | 80 ms | Short feedback |
| `--cui-duration-fast` | 140 ms | Color, opacity |
| `--cui-duration-base` | 200 ms | Dialog opacity, mobile drawer |
| `--cui-duration-slow` | 300 ms | Spring release |
| `--cui-duration-glacial` | 400 ms | Longer transitions where needed |

- Press: [Button](../core-ui/src/lib/components/Button.svelte) and `.cui-button`
  scale to 0.94 over 300ms ([#416](https://lucianlabs.dev/uxui-prompt/#416));
  `.cui-icon-button` scales to 0.90 over 250ms. Use `--ux-spring` in both
  directions. Disabled controls stay still. Show [#086](https://lucianlabs.dev/uxui-prompt/#086)
  waiting dots only while a request is pending.
- [Tooltip](../core-ui/src/lib/components/Tooltip.svelte) adapts [#076](https://lucianlabs.dev/uxui-prompt/#076):
  wait 450ms for mouse hover, show immediately on keyboard focus. Enter over
  160ms. Glide between visible triggers over 320ms. Hide after 80ms; Escape
  and trigger clicks dismiss immediately. For 300ms after dismissal, other
  triggers also skip the initial delay. Give icon buttons accessible names.
- No decorative loops, page-load sequence or orbit spinner. Under reduced motion,
  show the final state without travel or transition delays. Check the preference
  in [JS](../core-ui/src/animations/index.ts) as well as CSS. Pause carousel
  autoplay on hover, focus or drag, and disable it for reduced motion.

## 4. Accent grammar

- **Primary action / focus**: use `--cui-primary` `#00f3ff` text and border
  on the filter-family cyan-tinted button. Give one action priority per task. Only solid
  cyan fills need `--cui-on-primary` `#041012` text (14:1).
- **Success / complete**: `--cui-success` `#2ee6a6`.
- **Ambient light**: `--cui-secondary` `#00ffa3` and `--cui-aurora` `#7000ff`.
  The latter was `--cui-accent` on main. Keep that deep violet out of text.
- **Accent / media**: `--cui-accent` `#a78bfa` — elite scores, season highlight.
- **Gold / premium**: `--cui-gold` `#ffb700`.
- **Warning**: `--cui-warning` `#ffbf54`. **Danger**: `--cui-danger` `#ff8792`.
- **Information**: `--cui-info` `#85c6ff`. Always pair status color with text or an icon.

## 5. Component patterns

### Filter and control family

Extracted from `origin/main` DiscoverFilterBar at `b535d0c`, not main’s
incompatible square torrent toolbar or bevelled core-ui button. The standalone
filter surface uses a 135° dark glass gradient, 30px blur/saturation and fine
top/bottom edges; no dotted panel wrapper. Reuse material only on standalone
toolbars, not nested data panels.

Controls share `--cui-control-*`: 10px enclosing radius, 8px inner radius,
neutral fill/hover, recessed track, cyan 14%→6% selected gradient and 30% edge.
Use the same selection plate in sidebar navigation and Settings/header tabs.
Lucian #416 moves the full selected segment instead of an underline; #417
moves the sidebar plate without a separate rail/dot language. Button states
use these same tokens; keep semantic danger/disabled/loading distinctions.

Filter bars and media cards copy mounted main typography and styling exactly: font family, size, weight, tracking, casing, geometry, scrims and hover appearance. Do not normalize mono uppercase filter segments into body-font labels. Discover and Library retain their distinct card composition. Exceptions are accessible contrast/focus, 44px coarse-pointer targets, native picker dialogs, reduced motion and truthful V3 status. Publisher/Region remain visibly labeled first-class filters; preserve existing provider/country semantics and callbacks. No parallel components.

### PageHeader

Use the `pageHeader` store for [desktop titles and Settings tabs](../frontend/src/lib/components/layout/PageHeader.svelte).
Keep status and counts inline when space permits. If a detail page or Smart
Search supplies the h1, the header gives context instead of repeating it.

### Sidebar nav (Lucian #417)

The [sidebar](../frontend/src/lib/components/layout/AppSidebar.svelte) keeps [#417](https://lucianlabs.dev/uxui-prompt/#417)'s
600ms width spring and 550ms selection spring. Mark the current route with
`aria-current`, a cyan label and the shared rounded control-selection plate. Keep 18px
Lucide icons and accessible link names while labels fade. Keep the toggle
reachable while the rail opens or closes.

### First run

- [Sign in](https://lucianlabs.dev/uxui-prompt/#062): reveal the password on request.
- [Copy](https://lucianlabs.dev/uxui-prompt/#008): show the check only after a successful
  copy. On failure, keep the API key selectable and explain how to copy it manually.
- [Setup](https://lucianlabs.dev/uxui-prompt/#042): use six fixed markers. Advance the line,
  mark the current step with `aria-current="step"` and focus the new heading.
- [Provider switches](https://lucianlabs.dev/uxui-prompt/#433): keep a native checkbox
  with `role="switch"`, a visible On/Off label and a stable accessible name.
  Widen the thumb over 300ms while the pointer or Space is down. On toggle,
  slide it over 550ms. Both use `cubic-bezier(.3, 1.5, .5, 1)`. Clear the press
  on release or cancellation. With reduced motion, show the new state immediately.
  The [setup switch](../frontend/src/routes/setup/+page.svelte)
  is 44×24px with a mint thumb when checked. Shared `input.cui-switch` uses
  the same timing with a 54×32px track that turns cyan when checked.

### Tabs (Lucian #416)

For [TabIndicator](../frontend/src/lib/components/ui/TabIndicator.svelte), follow
[#416](https://lucianlabs.dev/uxui-prompt/#416): moving right, animate `left` for
620ms and `right` for 380ms. Reverse the timings moving left. Both edges use
`cubic-bezier(.3, 1.25, .45, 1)` so the leading edge stretches ahead. Snap on
first paint, resize and `prefers-reduced-motion: reduce`. Support Left/Right,
Home and End. Keep the selected tab in view. When `aria-controls` points to
another `tabpanel`, bring it in from 22px along the direction of travel over
600ms and fade it in over 350ms. Never slide a filtered list or the whole page.

### Context menu (Lucian #038)

Fit the [Downloads menu](../frontend/src/lib/components/downloads/DownloadsContextMenus.svelte)
inside the viewport before animating. As in [#038](https://lucianlabs.dev/uxui-prompt/#038),
scale from the corner nearest the invocation point, even when placement flips.
Start at `scale(0.85)` and zero opacity. Fade in over 150ms with `--ux-ease`
while scaling to full size over 400ms with `--ux-spring`. Up/Down, Home and End
move focus. Escape closes the menu and restores focus. Skip the entrance under
reduced motion.

### Trending carousel (Lucian #339)

Use [#339](https://lucianlabs.dev/uxui-prompt/#339)'s horizontal drag and velocity-based
snap in the [carousel](../frontend/src/lib/components/Carousel3D.svelte). Preserve
vertical scrolling. A drag must not open a title. Provide previous/next buttons
and Left/Right, Home and End keys. Only the centered title accepts clicks or
focus. With one title, omit the wings, navigation and autoplay. With reduced
motion, snap without a glide.

### Poster card

In Discover and Library, use the [shared frame](../core-ui/styles/media-card.css)
with [#049](https://lucianlabs.dev/uxui-prompt/#049) layered motion. Keep the 2:3
frame stable and `.poster-caption` visible over a bottom scrim without hover.
Set `.poster-title` in Outfit 700 at 16px (14px below 174px card width, 18px
at ≥220px). Keep `.poster-meta` at 12px. Tint the edge without clipping focus.

Main has two mounted card variants, not the generic core-ui component:
[managed cards](../frontend/src/lib/components/MediaCard.svelte) serve Library
and recents; [discovery cards](../frontend/src/lib/components/cards/MediaCard.svelte)
serve Discover and related titles. Reuse their status rules in Library list rows
and collection cards. Preserve main's 4px movie/discovery status stripe. TV
recents use a top coverage track; Library TV uses progress and counts in the
bottom caption. Unknown or zero coverage never fills the track.

[Shared status logic](../frontend/src/lib/utils/mediaCardStatus.ts) keeps ownership,
monitoring and transfer phase independent. Downloaded movies stay green when
unmonitored. Incomplete monitored TV is red; incomplete unmonitored TV amber.
Verified continuing coverage is cyan; verified ended completeness green.
Unknown coverage stays neutral/amber, never complete. Pair colors with visible
status text and accessible names. Missing library data means unavailable, not
outside the library. Legacy server counts are labeled catalog episodes; full
catalog counts alone never claim released-episode completeness.

Backend coverage counts canonical regular-season episodes, excludes known future
unowned episodes, includes undated episodes and early owned releases. Owned
counts represent episodes, not download files. Preserve raw catalog fields.
Match transfers by media kind and exact provider IDs, preferring canonical TVDB
for managed TV. Never match title substrings or infer identity from a route.
Queued/resolving/downloading/placing/importing phases use violet; paused/waiting
use amber. Failed/cancelled/completed tasks cannot manufacture ownership.
Completion/resync refreshes shared library snapshots, never one request or
subscription per poster. Add/search defaults remain off; manual grabs remain
available.


### Modal

The [shared dialog](../core-ui/src/lib/components/Modal.svelte) takes only the
entrance from [#269](https://lucianlabs.dev/uxui-prompt/#269). Start 16px below
rest at 0.96 scale. Settle over 350ms and fade in over 200ms. Use an opaque
panel, an accent banner, a 20px Outfit title and 14px subtitle. Trap focus,
support Escape and dismiss immediately, restoring focus to the trigger if present.

### Search and queue

Group TV results by managed Library season and episode numbers first. Distinguish
owned episodes from eligible releases and show remaining gaps. An unverified
`season_pack` label is not coverage. Count each multi-episode release once when
queuing it, even if it fills several gaps.

For [queue progress](../frontend/src/lib/components/downloads/QueueProgress.svelte), adapt
[#083](https://lucianlabs.dev/uxui-prompt/#083) to server data. Use an indeterminate
track while waiting and fill the same track for measured progress. Keep the
stage label readable without movement. Never simulate percentage or completion.

### Dashboard and calendar

Use [#096](https://lucianlabs.dev/uxui-prompt/#096) for the [speed chart](../frontend/src/lib/components/SpeedGraph.svelte):
scrub with a pointer or arrow keys, jump with Home and End, return to live data
with Escape. The [calendar range arrows](../frontend/src/lib/components/calendar/CalendarToolbar.svelte)
follow [#431](https://lucianlabs.dev/uxui-prompt/#431): press to 0.86 over 100ms
and spring back over 400ms. Keep the date range legible throughout.

## 6. Layout grid

- Desktop (≥1280px): use main’s 280px rail (`--cui-sidebar-width`), 96px
  collapsed (`--cui-sidebar-collapsed-width`) and 72px minimum header height
  (`--cui-header-height`).
- Compact (768–1279px): use a 216px rail (72px collapsed) and 64px minimum
  header. The [shell](../frontend/src/routes/+layout.svelte)
  controls when to auto-collapse the rail. Respect a user's explicit toggle.
- Mobile takes precedence at ≤767px wide or ≤500px high with a coarse pointer.
  Use the mobile header, bottom navigation and drawer. Respect safe areas.
  Trap focus in the open drawer. Escape returns focus to its trigger.
- Default page padding `--cui-screen-margin`: 32px at ≥1280px, 24px at 768–1279px,
  16px below. Section gap `--cui-row-spacing` 32px; within-group gaps ≤ half that.
- Controls `--cui-control-height` 40px (44px coarse pointer); rows
  `--cui-row-height` 56px; touch target `--cui-touch-min` 44px.
- [Dashboard](../frontend/src/routes/+page.svelte): target a 70:30 desktop split
  between artwork and schedule, with `--cui-space-md` insets and gaps. At 1440×900
  the columns scroll independently. Stack at ≤1080px wide. When stacked or below
  800px high, let the main column scroll with the page. The schedule can still scroll.
- Trending: in a 320px section, center a `min(600px, 76%)` × 180px slide between
  angled, inert wings. On a narrow stage, let the carousel widen the slide and
  wrap its filters. Use the stage width, not the viewport, for these adjustments.
- Discover and Library: five poster columns at 1440px with bottom overlay captions.
  Reflow at smaller widths. [Discover](../frontend/src/lib/components/discover/DiscoverResultsGrid.svelte)
  uses one landscape column at ≤768px, even with the tablet rail. Keep Library’s
  list view separate from its poster grid.

## 7. Revision checklist

- [ ] Surface, line and field colors come from tokens. Use `--cui-input-border`
      for field edges and `--cui-input-focus` on focus, not the glass seam.
- [ ] No nested glass or `clip-path` on a focus target. Body contrast ≥4.5:1.
- [ ] Focus stays visible. Start with the global 2px cyan outline and 2px offset.
- [ ] Keyboard, coarse pointer and a 375px viewport can reach the same actions.
      Guard hover-only styling with `@media (hover: hover)`.
- [ ] Check rapid selection changes, reduced motion, missing artwork, empty results,
      partial progress and a failed action. Preserve labels and recovery actions.

## 8. Migration

Use shared `--cui-*` tokens for new work. Keep the `.glass-*` shell classes;
legacy aliases such as `--bg-app` exist for old consumers. Import the backdrop
once through the app stylesheet. Reuse the `--ux-*` bridge for Lucian ports:
`--ux-accent` maps to `--cui-primary`, `--ux-ink` to `--cui-text-primary`.
Keep the MIT credit and element link in the port. See the [design record](../.impeccable/design-full.md)
for the main-to-v3 comparison.
