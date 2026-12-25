<script lang="ts">
  import { untrack } from 'svelte';
  import { Badge, dubbingStatusBadge, type BadgeSpec } from '@media-set/core-ui';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';

  interface Props {
    path?: string | null;
    compact?: boolean;
    showMissing?: boolean;
  }

  let { path = null, compact = true, showMissing = false }: Props = $props();

  const available = $derived(capabilities.has('dubbing'));
  const info = $derived(available ? dubbingStore.infoForPath(path) : null);
  const status = $derived(info?.status ?? null);

  $effect(() => {
    if (!available || !path) return;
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

{#if available && info && (status !== 'none' || showMissing)}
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
</style>
