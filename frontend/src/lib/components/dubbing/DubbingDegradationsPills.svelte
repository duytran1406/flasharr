<script lang="ts">
  import { AlertTriangle, Info, OctagonAlert } from 'lucide-svelte';
  import type { DubbingDegradation } from '$lib/api/dubbing';

  interface Props {
    degradations?: DubbingDegradation[] | null;
    compact?: boolean;
  }

  let { degradations = [], compact = false }: Props = $props();

  function safeSeverity(raw: unknown): 'info' | 'warn' | 'error' {
    const s = typeof raw === 'string' ? raw.trim().toLowerCase() : '';
    if (s === 'info' || s === 'error') return s;
    return 'warn';
  }

  function safeText(raw: unknown, fallback = ''): string {
    return typeof raw === 'string' ? raw.trim() : fallback;
  }

  function formatTooltip(d: DubbingDegradation): string {
    const sev = safeSeverity(d.severity).toUpperCase();
    const stage = safeText(d.stage, 'unknown');
    const component = safeText(d.component, 'unknown');
    const reason = safeText(d.reason);
    const fb = safeText(d.fallback);
    const parts = [`[${sev}] ${stage} · ${component}`];
    if (reason) parts.push(`Reason: ${reason}`);
    if (fb) parts.push(`Fallback: ${fb}`);
    return parts.join('\n');
  }

  const items = $derived(
    Array.isArray(degradations)
      ? degradations.filter((d): d is DubbingDegradation => Boolean(d && typeof d === 'object'))
      : [],
  );
</script>

{#if items.length > 0}
  <div
    class="ddp-list"
    class:is-compact={compact}
    role="list"
    aria-label={`Pipeline degradations (${items.length})`}
  >
    {#each items as item, idx (`${item.stage ?? ''}:${item.component ?? ''}:${idx}`)}
      {@const sev = safeSeverity(item.severity)}
      {@const stage = safeText(item.stage, 'unknown')}
      {@const component = safeText(item.component, 'unknown')}
      {@const reason = safeText(item.reason)}
      {@const fb = safeText(item.fallback)}
      <span
        class="ddp-pill"
        class:is-info={sev === 'info'}
        class:is-warn={sev === 'warn'}
        class:is-error={sev === 'error'}
        role="listitem"
        title={formatTooltip(item)}
      >
        {#if sev === 'error'}
          <OctagonAlert size={11} aria-hidden="true" />
        {:else if sev === 'info'}
          <Info size={11} aria-hidden="true" />
        {:else}
          <AlertTriangle size={11} aria-hidden="true" />
        {/if}
        <span class="ddp-sev">{sev.toUpperCase()}</span>
        <span class="ddp-loc">{stage}/{component}</span>
        {#if reason}
          <span class="ddp-reason">{reason}</span>
        {/if}
        {#if fb}
          <span class="ddp-fallback">→ {fb}</span>
        {/if}
      </span>
    {/each}
  </div>
{/if}

<style>
  .ddp-list {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 5px;
  }

  .ddp-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    padding: 2px 7px;
    border-radius: 6px;
    font-size: 11px;
    line-height: 1.3;
    border: 1px solid color-mix(in srgb, var(--cui-warning) 45%, transparent);
    background: color-mix(in srgb, var(--cui-warning) 12%, transparent);
    color: var(--cui-warning);
  }

  .ddp-pill.is-info {
    border-color: color-mix(in srgb, var(--cui-accent) 45%, transparent);
    background: color-mix(in srgb, var(--cui-accent) 12%, transparent);
    color: var(--cui-accent);
  }

  .ddp-pill.is-error {
    border-color: color-mix(in srgb, var(--cui-danger) 50%, transparent);
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    color: var(--cui-danger);
  }

  .ddp-sev {
    font-weight: 700;
    font-size: 9.5px;
    letter-spacing: 0.04em;
    flex-shrink: 0;
  }

  .ddp-loc {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .ddp-reason,
  .ddp-fallback {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
  }

  .ddp-list.is-compact .ddp-pill {
    padding: 1px 6px;
    font-size: 10.5px;
  }

  .ddp-list.is-compact .ddp-reason {
    max-width: 180px;
  }

  .ddp-list.is-compact .ddp-fallback {
    max-width: 120px;
  }
</style>
