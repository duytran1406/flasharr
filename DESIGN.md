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
