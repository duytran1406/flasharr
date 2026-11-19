<script lang="ts">
  import { Badge } from "@media-set/core-ui";
  import type { MediaCardBadge } from "./media-card.types";

  interface Props {
    badge?: MediaCardBadge;
    statusLabel?: string | null;
    mediaType?: 'movie' | 'tv';
    showMediaType?: boolean;
  }

  let {
    badge,
    statusLabel,
    mediaType,
    showMediaType = false,
  }: Props = $props();
</script>

{#if statusLabel}
  <span class="status-pill">{statusLabel}</span>
{/if}

{#if badge}
  <Badge
    text={badge.text}
    variant={(badge.variant as any) ?? 'primary'}
    color={badge.color}
    size="xs"
    noDot
  />
{/if}

{#if showMediaType && mediaType}
  <Badge text={mediaType.toUpperCase()} variant="source" size="xs" noDot />
{/if}

<style>
  .status-pill {
    display: inline-flex;
    width: fit-content;
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    border: 1px solid var(--cui-glass-border-active);
    clip-path: polygon(
      3px 0,
      calc(100% - 3px) 0,
      100% 3px,
      100% calc(100% - 3px),
      calc(100% - 3px) 100%,
      3px 100%,
      0 calc(100% - 3px),
      0 3px
    );
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-glass-heavy));
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    line-height: 1;
    white-space: nowrap;
  }
</style>
