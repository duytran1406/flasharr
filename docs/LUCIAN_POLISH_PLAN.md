# Lucian UX/UI Polish Pass (M7)

**Status:** Planning phase — agents still running

## Token Mapping
Created `frontend/src/lib/styles/lucian-tokens.css` mapping `--ux-*` to `--cui-*`.

## Elements Selected for Polish Pass

| Element | ID | Use Case | Target Component |
|---------|-----|----------|------------------|
| Type-the-name delete confirmation | #269 | M7-13 DeleteDialog | `lib/components/library/DeleteDialog.svelte` |
| Stacking toasts | #070 | Global toast system | `lib/components/Toasts.svelte` (existing) |
| Skeleton that blooms into content | #079 | Loading states | `lib/components/media-card/SkeletonCard.svelte` |
| Sliding pill tabs | #039 | Library page tabs | `routes/library/+page.svelte` tab bar |
| Queue bar turning into progress | #083 | Queue page rows | `routes/arr/queue/+page.svelte` |
| Empty search that loosens filters | #092 | Discover empty state | `routes/discover/+page.svelte` |
| Plan radio cards | #015 | Quality profile picker | M7-13 AddDialog quality selector |

## Polish Pass Workflow

1. **Wait for all five agents to complete** (M7-3, M7-4, M7-5, M7-6, M7-13/14)
2. **Import Lucian tokens** in `app.css` or a global layout file
3. **Fetch selected elements** via `node scripts/lucian-uxui.mjs get 269 070 079 039 083 092 015`
4. **Port each element** to Svelte following `references/porting.md`:
   - Keep Lucian's structure, motion values, accessibility
   - Adapt to Svelte 5 runes (`$state`, `$derived`, `$props`)
   - Use `bind:this` for root element
   - Run cleanup in `onDestroy`
   - Replace sample content with Flasharr data
5. **Replace or enhance existing components**:
   - DeleteDialog: replace with #269 type-to-confirm
   - Toasts: replace with #070 stacking toasts
   - SkeletonCard: replace with #079 bloom effect
   - Library tabs: replace with #039 pill tabs
   - Queue rows: add #083 progress animation
   - Discover empty: add #092 filter suggestion
   - Quality picker: use #015 radio cards
6. **Verify**:
   - Light and dark themes
   - 375px mobile width
   - Keyboard navigation
   - `prefers-reduced-motion`
   - No console errors

## License Requirement
Each ported component must keep the Lucian license comment at the top:
```
<!-- Lucian UX/UI Prompt #ID · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#ID -->
```

## Notes
- Agents are building functional components; polish pass adds Lucian's interaction design
- No conflicts: agents don't touch `lib/styles/lucian-tokens.css`
- Token mapping uses `color-mix()` for `--ux-accent-soft`; fallback needed for older browsers
