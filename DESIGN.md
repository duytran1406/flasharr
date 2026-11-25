---
version: alpha
name: Flasharr Cyber-Dark Elite
description: Dark-only interface built on --cui-* tokens from core-ui/styles/tokens.css; this front matter mirrors those values.
omitted:
  - components
colors:
  primary: "#00f3ff"
  secondary: "#00ffa3"
  accent: "#7000ff"
  gold: "#ffb700"
  success: "#22c55e"
  warning: gold
  danger: "#ff5252"
  info: "#2196f3"
  surface-0: "#010203"
  surface-1: "#050810"
  surface-2: "#0a0c12"
  surface-3: "#0e1018"
  text-primary: "#e2e8f0"
  text-secondary: "#94a3b8"
  text-tertiary: "#718096"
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
  sm: 0px
  md: 0px
  lg: 0px
  xl: 0px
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
Don't:
- Add a light theme, a theme toggle, or any `[data-theme="light"]` rule.
- Use `rgba(0, 243, 255, …)` literals; use `color-mix(in srgb, var(--cui-primary) …)`.
- Use a one-sided left border as a severity marker (craft-floor refused it); tint the
- Put a kicker / eyebrow label above a heading; the heading carries its own weight.
- Decorate with glass or blur — use them as a specific structural effect.
- Use sparkle / progress-ring / soft-shadow rounded-rect as a stand-in for content.
- Use a system face (Impact, Arial Black) as the display voice; Outfit and Neotriad are
- Add an orchestrated page-load animation on Operate surfaces.
Do:
- Read every color from a `--cui-*` token; tinted variants through `color-mix`.
- Route page chrome through the `pageHeader` store, never through `innerHTML` on
- Apply halftone texture masked to one edge on large flat surfaces.
- Keep corners sharp on structural chrome; tight radius on small controls.
- Name failures: every error states what broke and what to do next.
- Respect the text ladder: `--cui-text-primary` → `--cui-text-secondary` →
Map: docs/DESIGN_LANGUAGE.md
Map: core-ui/styles/tokens.css
Full: .impeccable/design-full.md (read a section when you need its detail)
