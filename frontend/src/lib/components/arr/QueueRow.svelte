<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { Badge, Button, type BadgeVariant } from '@media-set/core-ui';
  import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';

  interface Props {
    item: QueueItemDto;
    onRemove: (id: number) => void;
    onGrab: (id: number) => void;
  }

  let { item, onRemove, onGrab }: Props = $props();

  const etaText = $derived(item.eta < 0 ? '-' : `${Math.round(item.eta)}s`);
  const isMovie = $derived(item.library.trim().toLowerCase() === 'radarr');
  const clampedPct = $derived(
    Number.isFinite(item.progress) ? Math.max(0, Math.min(100, item.progress)) : 0,
  );
  const statusLower = $derived(item.status.trim().toLowerCase());
  const isTerminal = $derived(['completed', 'failed', 'cancelled', 'paused'].includes(statusLower));
  const isDone = $derived(statusLower === 'completed' || clampedPct >= 100);
  const isDeterminate = $derived(clampedPct > 0 || isTerminal);

  const stageVariant = $derived.by<BadgeVariant>(() => {
    if (statusLower === 'failed' || statusLower === 'cancelled') return 'danger';
    if (isDone) return 'success';
    if (statusLower === 'paused') return 'grey';
    if (statusLower === 'held' || statusLower === 'waiting') return 'warning';
    return 'primary';
  });
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td>
    <Badge variant={isMovie ? 'success' : 'primary'} size="xs">{item.library}</Badge>
  </td>
  <td>
    <Badge variant={stageVariant} size="xs">
      <span class="u083-stage-dot" class:is-live={!isTerminal} aria-hidden="true"></span>
      <span>{item.status}</span>
    </Badge>
  </td>
  <td class="progress-cell">
    <div
      class="progress u083-trk"
      class:is-det={isDeterminate}
      class:is-done={isDone}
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
    <span class="pct">{isDeterminate ? `${Math.round(clampedPct)}%` : 'QUEUED'}</span>
  </td>
  <td class="eta">{etaText}</td>
  <td class="actions">
    <Button
      variant="primary"
      size="sm"
      icon="download"
      onclick={() => onGrab(item.id)}
      title="Grab"
    >
      Grab
    </Button>
    <Button
      variant="danger"
      size="sm"
      icon="close"
      onclick={() => onRemove(item.id)}
      title="Remove"
    >
      Remove
    </Button>
  </td>
</tr>

<style>
  .title {
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-weight: 500;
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
  .progress-cell {
    white-space: nowrap;
  }
  .progress {
    position: relative;
    display: inline-block;
    width: 5.5rem;
    height: 7px;
    vertical-align: middle;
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
  .pct,
  .eta {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .pct {
    margin-left: var(--cui-space-xs);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }
</style>
