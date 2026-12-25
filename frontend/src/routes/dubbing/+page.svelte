<script lang="ts">
  import { AudioLines, ExternalLink, RefreshCw, Settings2, SlidersHorizontal } from 'lucide-svelte';
  import { afterNavigate } from '$app/navigation';
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { Badge, Button } from '@media-set/core-ui';
  import {
    approveDubbingBatch,
    approveJob,
    cancelDubbingBatch,
    cancelJob,
    deleteBatch,
    deleteJob,
    fetchDubbingSettings,
    formatDubbingApiError,
    reconcileDubbingJobTts,
    retryDubbingJob,
    type DubbingApprovePayload,
    type DubbingConfigDto,
    type RetryDubbingJobRequest,
  } from '$lib/api/dubbing';
  import { formatBatchApproveToast } from '$lib/components/dubbing/dubbingManagementHelpers';
  import DubbingQueueTable from '$lib/components/dubbing/DubbingQueueTable.svelte';
  import DubbingRuntimeSettingsModal from '$lib/components/dubbing/DubbingRuntimeSettingsModal.svelte';
  import DubbingTelemetryStrip from '$lib/components/dubbing/DubbingTelemetryStrip.svelte';
  import DubbingSettingsCard from '$lib/components/settings/DubbingSettingsCard.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ensureRealtimeStatusSync, isRealtimeConnected } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import { loadMediaPosterIndex, type MediaPosterIndex } from '$lib/utils/mediaPosterLookup';

  let loading = $state(true);
  let refreshing = $state(false);
  let showConnectionCard = $state(false);
  let config = $state<DubbingConfigDto | null>(null);
  let posterIndex = $state<MediaPosterIndex | null>(null);

  let busyIds = new SvelteSet<string>();
  let handledQueryJob = '';

  let viewerMode = $derived(authStore.isViewer);
  let viewerEnabled = $state(false);
  const configured = $derived(
    viewerMode ? viewerEnabled : Boolean(config?.enabled && config?.api_key_set),
  );

  const connectionState = $derived.by(() => {
    if (!configured || dubbingStore.healthError) {
      return { label: 'Offline', tone: 'danger' as const };
    }
    if ($isRealtimeConnected) {
      return { label: 'Live', tone: 'success' as const };
    }
    return { label: 'Reconnecting', tone: 'warning' as const };
  });

  const lastSyncedLabel = $derived.by(() => {
    const ts = dubbingStore.lastSyncedAt;
    if (!ts) return null;
    return new Date(ts).toLocaleTimeString('en-US', {
      hour12: false,
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  });

  async function syncNow() {
    refreshing = true;
    try {
      await Promise.allSettled([dubbingStore.refreshHealth(), dubbingStore.refreshBatches(50)]);
      if (dubbingStore.selectedDetailJobId) {
        await dubbingStore.refreshSelectedJobDetail();
      }
    } finally {
      refreshing = false;
    }
  }

  async function loadAll(initial = false) {
    if (initial) loading = true;
    else refreshing = true;
    try {
      if (authStore.isViewer) {
        await capabilities.load();
        viewerEnabled = capabilities.has('dubbing');
        if (!viewerEnabled) {
          dubbingStore.health = null;
          dubbingStore.batches = [];
        } else {
          await Promise.allSettled([dubbingStore.refreshHealth(), dubbingStore.refreshBatches(50)]);
          if (dubbingStore.selectedDetailJobId) {
            await dubbingStore.refreshSelectedJobDetail();
          }
          const queryJob = $page.url.searchParams.get('job')?.trim();
          if (queryJob && queryJob !== handledQueryJob) {
            handledQueryJob = queryJob;
            void dubbingStore.openJobInspector(queryJob);
          }
        }
        return;
      }
      const cfg = await fetchDubbingSettings();
      config = cfg;
      if (!cfg.enabled || !cfg.api_key_set) {
        showConnectionCard = true;
        dubbingStore.health = null;
        dubbingStore.batches = [];
      } else {
        await Promise.allSettled([
          dubbingStore.refreshHealth(),
          dubbingStore.refreshBatches(50),
          capabilities.load(),
        ]);
        if (dubbingStore.selectedDetailJobId) {
          await dubbingStore.refreshSelectedJobDetail();
        }
        const queryJob = $page.url.searchParams.get('job')?.trim();
        if (queryJob && queryJob !== handledQueryJob) {
          handledQueryJob = queryJob;
          void dubbingStore.openJobInspector(queryJob);
        }
      }
    } catch (err) {
      dubbingStore.healthError = formatDubbingApiError(err, 'Unable to load Dubarr status.');
      showConnectionCard = true;
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  async function runAction(id: string, task: () => Promise<unknown>, successMsg: string) {
    if (!id || busyIds.has(id)) return;
    busyIds.add(id);
    try {
      await task();
      toasts.success(successMsg);
      await Promise.allSettled([dubbingStore.refreshBatches(50), dubbingStore.refreshHealth()]);
      if (dubbingStore.selectedDetailJobId === id) {
        await dubbingStore.refreshSelectedJobDetail();
      }
    } catch (err) {
      toasts.error(formatDubbingApiError(err));
    } finally {
      busyIds.delete(id);
    }
  }

  function handleApproveJob(jobId: string, payload?: DubbingApprovePayload) {
    const req: DubbingApprovePayload = payload ?? {
      strategy: 'recommended_fallback',
      acknowledge_recheck: true,
    };
    const label = req.strategy === 'keep_original' ? 'Keep Original' : 'Recommended Fallback';
    void runAction(jobId, () => approveJob(jobId, req), `Job ${jobId} approved (${label}).`);
  }

  function handleApproveBatch(batchId: string, payload?: DubbingApprovePayload) {
    if (!batchId || busyIds.has(batchId)) return;
    const req: DubbingApprovePayload = payload ?? {
      strategy: 'recommended_fallback',
      acknowledge_recheck: true,
    };
    const label = req.strategy === 'keep_original' ? 'Keep Original' : 'Recommended Fallback';
    busyIds.add(batchId);
    void (async () => {
      try {
        const res = await approveDubbingBatch(batchId, req);
        toasts.success(formatBatchApproveToast(res, label));
        await Promise.allSettled([dubbingStore.refreshBatches(50), dubbingStore.refreshHealth()]);
        if (dubbingStore.selectedDetailJobId) {
          await dubbingStore.refreshSelectedJobDetail();
        }
      } catch (err) {
        toasts.error(formatDubbingApiError(err));
      } finally {
        busyIds.delete(batchId);
      }
    })();
  }

  function handleCancelJob(jobId: string) {
    void runAction(jobId, () => cancelJob(jobId), `Job ${jobId} cancelled.`);
  }

  function handleRetryJob(jobId: string, optionsOrEnableAsr?: boolean | RetryDubbingJobRequest) {
    const body: RetryDubbingJobRequest =
      typeof optionsOrEnableAsr === 'boolean'
        ? optionsOrEnableAsr
          ? { from_step: 'transcribing', enable_asr: true }
          : { from_step: 'auto' }
        : (optionsOrEnableAsr ?? { from_step: 'auto' });
    const msg =
      body.from_step === 'publishing'
        ? `Retrying publish for ${jobId} ($0).`
        : body.enable_asr
          ? `Retrying ${jobId} with Whisper ASR.`
          : body.from_step && body.from_step !== 'auto'
            ? `Resuming ${jobId} from ${body.from_step}.`
            : `Retrying ${jobId}.`;
    void runAction(jobId, () => retryDubbingJob(jobId, body), msg);
  }

  function handleReconcileTts(jobId: string) {
    void runAction(
      jobId,
      () => reconcileDubbingJobTts(jobId, { resume: true, clear_provider_hold: true }),
      `Reconciled TTS holds and resumed ${jobId}.`,
    );
  }

  function handleDeleteJob(jobId: string) {
    void runAction(
      jobId,
      async () => {
        await deleteJob(jobId);
        if (dubbingStore.selectedDetailJobId === jobId) {
          dubbingStore.closeJobInspector();
        }
      },
      `Job ${jobId} deleted.`,
    );
  }

  function handleCancelBatch(batchId: string) {
    void runAction(batchId, () => cancelDubbingBatch(batchId), `Batch ${batchId} cancelled.`);
  }

  function handleDeleteBatch(batchId: string) {
    void runAction(batchId, () => deleteBatch(batchId), `Batch ${batchId} deleted.`);
  }

  afterNavigate(({ to }) => {
    if (!to?.url.pathname.startsWith('/dubbing')) return;
    if (configured) {
      void syncNow();
      const queryJob = to.url.searchParams.get('job')?.trim();
      if (queryJob && queryJob !== handledQueryJob) {
        handledQueryJob = queryJob;
        void dubbingStore.openJobInspector(queryJob);
      }
    }
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'dubbing',
      title: 'Dubbing',
    });
    void loadMediaPosterIndex().then((idx) => {
      posterIndex = idx;
    });
    ensureRealtimeStatusSync();
    const unmount = dubbingStore.mountManagement();
    void loadAll(true);
    return () => {
      unmount();
    };
  });
</script>

<svelte:head>
  <title>Dubbing - Flasharr</title>
</svelte:head>

<div class="dubbing-page" class:is-scrollable={showConnectionCard || !configured}>
  <header class="dp-head">
    <div class="dp-title">
      <span class="dp-title-icon" aria-hidden="true">
        <AudioLines size={17} />
      </span>
      <div class="dp-title-copy">
        <div class="dp-title-row">
          <h1>Dubarr Management</h1>
          <Badge tone={connectionState.tone} size="xs" dot>{connectionState.label}</Badge>
          {#if lastSyncedLabel}
            <span class="dp-synced mono">Synced {lastSyncedLabel}</span>
          {/if}
        </div>
        <p class="dp-sub">
          Monitor GPU telemetry, configure live BYOK TTS and Whisper ASR settings, and manage every
          dubbing batch and job.
        </p>
      </div>
    </div>
    <div class="dp-actions">
      {#if configured && !viewerMode}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (dubbingStore.runtimeSettingsOpen = true)}
        >
          <SlidersHorizontal size={15} aria-hidden="true" /> Dubarr Settings
        </Button>
      {/if}
      {#if !viewerMode}
        <Button variant="ghost" size="sm" onclick={() => (showConnectionCard = !showConnectionCard)}>
          <Settings2 size={15} aria-hidden="true" />
          {showConnectionCard ? 'Hide Connection' : 'Connection'}
        </Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        loading={refreshing}
        onclick={() => void (configured ? syncNow() : loadAll(false))}
      >
        <RefreshCw size={15} aria-hidden="true" /> Sync
      </Button>
    </div>
  </header>

  {#if dubbingStore.healthError}
    <p class="dp-callout dp-callout--danger" role="alert">{dubbingStore.healthError}</p>
  {/if}

  {#if !loading && !configured}
    <div class="bento-card dp-section dp-setup-callout">
      <div>
        <strong>Dubarr is not integrated yet</strong>
        <p class="dp-sub">
          {#if viewerMode}
            Dubarr integration is not enabled on this server.
          {:else}
            Connect your Dubarr server URL and API key in Settings → Integrations, then return here to
            monitor, configure runtime providers, and control every dubbing job.
          {/if}
        </p>
      </div>
      {#if !viewerMode}
        <Button variant="primary" size="sm" href="/settings?tab=integrations">
          <ExternalLink size={14} aria-hidden="true" /> Open Integrations
        </Button>
      {/if}
    </div>
  {/if}

  {#if !viewerMode && (showConnectionCard || !configured)}
    <DubbingSettingsCard onSaved={() => void loadAll(false)} />
  {/if}

  {#if !loading && configured}
    <DubbingTelemetryStrip
      health={dubbingStore.health}
      onOpenSettings={viewerMode ? undefined : () => (dubbingStore.runtimeSettingsOpen = true)}
    />

    <DubbingQueueTable
      batches={dubbingStore.batches}
      {posterIndex}
      loading={dubbingStore.batchesLoading}
      filter={dubbingStore.filter}
      search={dubbingStore.search}
      expandedBatches={dubbingStore.expandedBatches}
      liveByJobId={dubbingStore.liveByJobId}
      {busyIds}
      readOnly={viewerMode}
      onFilterChange={(f) => (dubbingStore.filter = f)}
      onSearchChange={(q) => (dubbingStore.search = q)}
      onToggleBatch={(id) => dubbingStore.toggleBatchExpanded(id)}
      onExpandAll={() => dubbingStore.expandAllBatches()}
      onCollapseAll={() => dubbingStore.collapseAllBatches()}
      onOpenDetail={(jobId) => void dubbingStore.openJobInspector(jobId)}
      onApproveJob={handleApproveJob}
      onApproveBatch={handleApproveBatch}
      onReviewCues={(jobId) => dubbingStore.openCueReview(jobId)}
      onCancelJob={handleCancelJob}
      onRetryJob={handleRetryJob}
      onReconcileTts={handleReconcileTts}
      onDeleteJob={handleDeleteJob}
      onCancelBatch={handleCancelBatch}
      onDeleteBatch={handleDeleteBatch}
    />
  {/if}
</div>

{#if !viewerMode}
  <DubbingRuntimeSettingsModal
    open={dubbingStore.runtimeSettingsOpen}
    onClose={() => (dubbingStore.runtimeSettingsOpen = false)}
    onSaved={() => {
      void dubbingStore.refreshHealth();
      void dubbingStore.refreshBatches(50);
    }}
  />
{/if}

<style>
  .dubbing-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    width: min(100%, 1440px);
    height: 100%;
    min-height: 0;
    box-sizing: border-box;
    margin: 0 auto;
    padding: var(--cui-space-sm) var(--cui-screen-margin);
    overflow: hidden;
  }

  .dubbing-page.is-scrollable {
    height: auto;
    overflow: visible;
  }

  .dp-head {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
  }

  .dp-title {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    flex: 1 1 320px;
  }

  .dp-title-icon {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    display: grid;
    place-items: center;
    background: var(--cui-tone-primary-bg);
    border: 1px solid var(--cui-tone-primary-border);
    color: var(--cui-primary);
  }

  .dp-title-copy {
    min-width: 0;
  }

  .dp-title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }

  .dp-title h1 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 800;
    line-height: 1.15;
    color: var(--cui-text-primary);
  }

  .dp-synced {
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .dp-sub {
    margin: 2px 0 0;
    max-width: none;
    font-size: var(--cui-text-xs);
    line-height: 1.35;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dp-actions {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .dp-setup-callout {
    flex: none;
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .dp-callout {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    font-size: var(--cui-text-xs);
  }

  .dp-callout--danger {
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
  }

  :global(.dp-section) {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 900px), (max-height: 620px) {
    .dubbing-page {
      height: auto;
      overflow: visible;
    }

    .dp-sub {
      white-space: normal;
    }
  }
</style>
