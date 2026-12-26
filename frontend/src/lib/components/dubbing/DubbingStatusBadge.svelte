<script lang="ts">
  import { untrack } from 'svelte';
  import { Badge, dubbingStatusBadge, type BadgeSpec } from '@media-set/core-ui';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import {
    formatStageLabel,
    resolvePoolBadge,
    statusBadgeTone,
  } from './dubbingManagementHelpers';

  interface Props {
    path?: string | null;
    status?: string | null;
    showPool?: boolean;
    compact?: boolean;
    showMissing?: boolean;
  }

  let {
    path = null,
    status: queueStatus = null,
    showPool = false,
    compact = true,
    showMissing = false,
  }: Props = $props();

  const available = $derived(capabilities.has('dubbing'));
  const info = $derived(available && !queueStatus ? dubbingStore.infoForPath(path) : null);
  const status = $derived(info?.status ?? null);
  const queueBadgeSpec = $derived(queueStatus ? dubbingStatusBadge(queueStatus) : null);
  const poolBadge = $derived(queueStatus && showPool ? resolvePoolBadge(queueStatus) : null);

  $effect(() => {
    if (!available || !path || queueStatus) return;
    const target = path;
    untrack(() => {
      dubbingStore.requestProbe([target]);
    });
  });

  function badgeMeta(raw: string): BadgeSpec & { title: string } {
    switch (raw.toLowerCase()) {
      case 'dubbed_mkv':
      case 'dubbed':
      case 'published': {
        const spec = dubbingStatusBadge('vietdub_mkv');
        return {
          ...spec,
          label: compact ? spec.label : 'VIETDUB · MKV',
          title: 'VietDub by Dubarr (remuxed MKV track · DUBBED_BY=media-dubbing)',
        };
      }
      case 'dubbed_sidecar':
      case 'sidecar': {
        const spec = dubbingStatusBadge('vietdub_mka');
        return {
          ...spec,
          label: compact ? spec.label : 'VIETDUB · MKA',
          title: 'VietDub by Dubarr (sidecar .vi.mka · hardlink preserved)',
        };
      }
      case 'review': {
        const spec = dubbingStatusBadge('dub_review');
        return {
          ...spec,
          label: compact ? spec.label : 'DUB · REVIEW',
          title: 'Dubarr Phase A complete — right-click to review & start dubbing',
        };
      }
      case 'processing':
      case 'running': {
        const spec = dubbingStatusBadge('dubbing');
        return {
          ...spec,
          label: 'DUBBING…',
          title: 'Dubbing in progress on Dubarr — right-click to view progress',
        };
      }
      default: {
        const spec = dubbingStatusBadge('no_dub');
        return {
          ...spec,
          label: compact ? spec.label : 'NO VIETDUB',
          title: 'No VietDub track by Dubarr detected yet — right-click to start dubbing',
        };
      }
    }
  }
</script>

{#if queueStatus && queueBadgeSpec}
  <span class="dub-badge-stack">
    <Badge
      tone={statusBadgeTone(queueStatus)}
      dot={queueBadgeSpec.dot}
      size="xs"
      text={formatStageLabel(queueStatus)}
    />
    {#if poolBadge}
      <span
        class="dub-pool-chip"
        class:is-waiting={poolBadge.waiting}
        data-tone={poolBadge.tone}
        title={`Pool: ${poolBadge.label}`}
      >
        {poolBadge.label}
      </span>
    {/if}
  </span>
{:else if available && info && (status !== 'none' || showMissing)}
  {@const meta = badgeMeta(status ?? 'none')}
  <span title={meta.title} class="dub-badge-wrap">
    <Badge tone={meta.tone} dot={meta.dot} size="xs" text={meta.label} />
  </span>
{/if}

<style>
  .dub-badge-wrap {
    display: inline-flex;
    align-items: center;
  }

  .dub-badge-stack {
    display: inline-flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    max-width: 100%;
  }

  .dub-pool-chip {
    display: inline-flex;
    align-items: center;
    padding: 1px 5px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-3));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.03em;
    line-height: 1.3;
    white-space: nowrap;
  }

  .dub-pool-chip.is-waiting {
    background: color-mix(in srgb, var(--cui-info) 10%, var(--cui-surface-3));
    color: var(--cui-info);
  }

  .dub-pool-chip[data-tone='warning'] {
    background: color-mix(in srgb, var(--cui-warning) 12%, var(--cui-surface-3));
    border-color: var(--cui-tone-warning-border);
    color: var(--cui-warning);
  }
</style>
