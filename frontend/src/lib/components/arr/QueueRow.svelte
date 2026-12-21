<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { Film, Info, Tv, X, Zap } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Activity Queue Row (`QueueRow.svelte`).
   * Keeps table rows tight and scannable while routing verbose stage notes and
   * removal confirmation through `@media-set/core-ui` `<Modal>` dialogs.
   */
  import { Badge, Button } from '@media-set/core-ui';
  import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';
  import {
    buildMediaMonogram,
    extractReleaseTraits,
    formatArrMediaKind,
    formatQueueBytes,
    formatQueueEta,
    humanizeQueueStage,
  } from './arrOpsHelpers';

  interface Props {
    item: QueueItemDto;
    onRemove: (id: number, library: string) => void;
    onGrab: (id: number, library: string) => void;
    onInspect?: (item: QueueItemDto) => void;
    onRequestRemove?: (item: QueueItemDto) => void;
  }

  let { item, onRemove, onGrab, onInspect, onRequestRemove }: Props = $props();

  const clampedPct = $derived(
    Number.isFinite(item.progress) ? Math.max(0, Math.min(100, item.progress)) : 0,
  );
  const kindMeta = $derived(formatArrMediaKind(item.library));
  const stage = $derived(humanizeQueueStage(item.status, clampedPct));
  const monogram = $derived(buildMediaMonogram(item.title));
  const traits = $derived(extractReleaseTraits(item.title).slice(0, 3));
  const isDeterminate = $derived(clampedPct > 0 || stage.isTerminal);
  const etaLabel = $derived(formatQueueEta(item.eta, item.status));
  const remainingLabel = $derived(
    item.size_left <= 0 ? 'Complete' : `${formatQueueBytes(item.size_left)} left`,
  );
</script>

<tr>
  <td class="cell-title">
    <div class="media-lead">
      <div class="monogram-box" class:is-movie={kindMeta.kind === 'movie'} aria-hidden="true">
        {monogram}
      </div>

      <div class="title-stack">
        <span class="release-title" title={item.title}>{item.title}</span>
        {#if traits.length > 0}
          <div class="meta-line">
            {#each traits as trait (trait)}
              <span class="trait-chip">{trait}</span>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </td>

  <td>
    <Badge variant={kindMeta.badgeVariant} size="xs">
      <span class="badge-icon"
        >{#if kindMeta.icon === 'movie'}<Film size={16} aria-hidden="true" />{:else}<Tv
            size={16}
            aria-hidden="true"
          />{/if}</span
      >
      <span>{kindMeta.label}</span>
    </Badge>
  </td>

  <td>
    <Badge variant={stage.variant} size="xs" title={stage.detail}>
      <span class="u083-stage-dot" class:is-live={stage.isLive} aria-hidden="true"></span>
      <span>{stage.label}</span>
    </Badge>
  </td>

  <td class="cell-progress">
    <div class="progress-wrap">
      <div
        class="progress u083-trk"
        class:is-det={isDeterminate}
        class:is-done={stage.isDone}
        role="progressbar"
        aria-label={`${item.title} progress`}
        aria-valuenow={isDeterminate ? Math.round(clampedPct) : undefined}
        aria-valuemin={0}
        aria-valuemax={100}
        style:--p={clampedPct / 100}
      >
        <span class="u083-seg a" aria-hidden="true"></span>
        <span class="u083-seg b" aria-hidden="true"></span>
        <span class="u083-fill" aria-hidden="true"></span>
      </div>
      <span class="pct">
        {isDeterminate
          ? `${clampedPct.toFixed(clampedPct > 0 && clampedPct < 100 ? 1 : 0)}%`
          : 'QUEUED'}
      </span>
    </div>
  </td>

  <td class="cell-mono">
    {#if item.size > 0}
      <span class="size-total">{formatQueueBytes(item.size)}</span>
      <span class="size-sub" class:is-done={item.size_left <= 0}>{remainingLabel}</span>
    {:else}
      <span class="muted-val">Pending</span>
    {/if}
  </td>

  <td class="cell-mono">
    <span class="eta" class:is-hold={stage.isHeld}>{etaLabel}</span>
  </td>

  <td class="cell-actions">
    <div class="actions">
      {#if stage.isHeld}
        <Button
          variant="primary"
          size="sm"
          onclick={() => onGrab(item.id, item.library)}
          title="Bypass delay hold and start downloading immediately"
          ><Zap size={16} aria-hidden="true" />
          Grab Now
        </Button>
      {/if}
      {#if onInspect}
        <button
          type="button"
          class="icon-btn"
          aria-label={`Inspect ${item.title}`}
          title="Inspect transfer details"
          onclick={() => onInspect(item)}
        >
          <Info size={16} aria-hidden="true" />
        </button>
      {/if}
      <button
        type="button"
        class="icon-btn danger"
        aria-label={`Remove ${item.title} from queue`}
        title="Remove from queue"
        onclick={() => {
          if (onRequestRemove) onRequestRemove(item);
          else onRemove(item.id, item.library);
        }}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  </td>
</tr>

<style>
  td {
    padding: 0.55rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tr:hover {
    background: var(--cui-surface-hover);
  }

  .cell-title {
    max-width: 26rem;
  }

  .media-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .monogram-box {
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-primary);
  }

  .monogram-box.is-movie {
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }

  .title-stack {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .release-title {
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .trait-chip {
    padding: 1px 5px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .badge-icon {
    display: inline-flex;
    font-size: 0.85rem;
    margin-inline-end: 3px;
  }

  .u083-stage-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
    flex: none;
  }

  .u083-stage-dot.is-live {
    animation: u083-blink 1.2s ease-in-out infinite;
  }

  @keyframes u083-blink {
    50% {
      opacity: 0.3;
    }
  }

  .cell-progress {
    white-space: nowrap;
  }

  .progress-wrap {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .progress {
    position: relative;
    display: inline-block;
    width: 6rem;
    height: 8px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg-heavy);
    overflow: hidden;
  }

  .u083-seg {
    position: absolute;
    top: 0;
    bottom: 0;
    background: var(--cui-primary);
    transition: opacity var(--cui-duration-slow) var(--cui-ease-emphasized);
  }

  .u083-seg.a {
    animation: u083-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
  }

  .u083-seg.b {
    animation: u083-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
  }

  @keyframes u083-a {
    0% {
      left: -35%;
      right: 100%;
    }
    60%,
    100% {
      left: 100%;
      right: -90%;
    }
  }

  @keyframes u083-b {
    0% {
      left: -200%;
      right: 100%;
    }
    60%,
    100% {
      left: 107%;
      right: -8%;
    }
  }

  .u083-fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 100%;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    opacity: 0;
    transition:
      transform 0.5s var(--cui-ease-emphasized),
      opacity 0.3s var(--cui-ease-emphasized),
      background 0.4s var(--cui-ease-emphasized);
  }

  .u083-trk.is-det .u083-seg {
    opacity: 0;
    animation-play-state: paused;
  }

  .u083-trk.is-det .u083-fill {
    opacity: 1;
  }

  .u083-trk.is-done .u083-fill {
    background: var(--cui-secondary);
  }

  @media (prefers-reduced-motion: reduce) {
    .u083-stage-dot.is-live,
    .u083-seg.a,
    .u083-seg.b {
      animation: none;
    }
    .u083-seg.a {
      left: 15%;
      right: 45%;
    }
    .u083-seg.b {
      display: none;
    }
  }

  .cell-mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .size-total {
    display: block;
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .size-sub,
  .muted-val {
    display: block;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .size-sub.is-done {
    color: var(--cui-secondary);
  }

  .pct,
  .eta {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }

  .eta.is-hold {
    color: var(--cui-gold);
    font-weight: 600;
  }

  .cell-actions {
    text-align: end;
    white-space: nowrap;
  }

  .actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    padding: 0;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .icon-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  .icon-btn.danger:hover {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
  }

  @media (pointer: coarse) {
    .icon-btn {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
</style>
