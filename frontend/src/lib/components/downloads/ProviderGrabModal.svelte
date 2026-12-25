<script lang="ts">
  import { CircleAlert, Download } from 'lucide-svelte';
  import { Badge, Button, Modal, Tag } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { formatBytes } from '$lib/utils/format';
  import {
    formatDebridBadgeCode,
    isOpaquePluginUuid,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';
  import type { RawSearchResult } from '$lib/components/smart-search/resultUtils';

  export type ProviderKind = 'fshare' | 'torrent' | 'torbox';

  interface Props {
    open: boolean;
    provider: ProviderKind;
    file: RawSearchResult | null;
    manual?: boolean;
    tmdb?: Record<string, unknown> | null;
    onClose: () => void;
    onSuccess?: () => void;
    onGrab?: (file: RawSearchResult) => Promise<{ duplicate: boolean }>;
  }

  let {
    open,
    provider,
    file,
    manual = false,
    tmdb = null,
    onClose,
    onSuccess,
    onGrab,
  }: Props = $props();

  let manualUrl = $state('');
  let submitting = $state(false);
  let error = $state('');

  $effect(() => {
    if (!open) {
      manualUrl = '';
      error = '';
    }
  });

  const rawTitle = $derived(String(file?.raw_title ?? file?.name ?? ''));
  const streamMeta = $derived(
    parseDebridStreamMeta(
      rawTitle,
      String(file?.origin_provider ?? file?.originProvider ?? file?.provider ?? ''),
    ),
  );
  const debridProvider = $derived(
    file?.debrid_provider ??
      normalizeDebridProviderName(
        file?.origin_provider ?? file?.originProvider ?? file?.provider,
      ) ??
      streamMeta.debridProvider ??
      'TorBox',
  );
  const cached = $derived(
    file?.cached === true ||
      file?.availability === 'cached' ||
      file?.debrid_cache_state === 'instant' ||
      streamMeta.debridCacheState === 'instant',
  );
  const badgeCode = $derived(
    file?.debrid_badge ?? formatDebridBadgeCode(debridProvider, cached ? 'instant' : 'download'),
  );
  const infoHash = $derived(file?.info_hash ?? file?.infoHash);
  const rawIndexer = $derived(file?.origin_indexer ?? file?.originIndexer ?? file?.indexer ?? null);
  const indexer = $derived.by(() => {
    const base = rawIndexer
      ? rawIndexer
          .split(',')
          .map((item) => item.trim())
          .filter((item) => item.length > 0 && !isOpaquePluginUuid(item))
          .join(' · ')
      : null;
    const ext = file?.extracted_indexer ?? streamMeta.extractedIndexer;
    if (base && ext && !base.toLowerCase().includes(ext.toLowerCase())) return `${base} · ${ext}`;
    return base || ext || null;
  });
  const displaySize = $derived(file?.size ?? streamMeta.extractedSizeBytes ?? 0);
  const displayTitle = $derived(streamMeta.cleanTitle || file?.name || 'Unnamed release');

  const modalTitle = $derived(
    provider === 'fshare'
      ? manual
        ? 'Add Fshare URL'
        : 'Queue Fshare download'
      : provider === 'torbox'
        ? `Queue ${debridProvider} download`
        : 'Queue torrent download',
  );

  const accent = $derived(provider === 'torbox' ? 'var(--cui-secondary)' : 'var(--cui-primary)');

  function close() {
    if (submitting) return;
    onClose();
  }

  async function submit() {
    if (submitting) return;
    error = '';
    submitting = true;
    try {
      if (onGrab && file && !manual) {
        const res = await onGrab(file);
        if (res.duplicate) {
          toasts.info('Already in download queue');
        } else {
          toasts.success(
            provider === 'torbox'
              ? `${debridProvider} download queued`
              : provider === 'torrent'
                ? 'Torrent queued'
                : 'Download added',
          );
        }
      } else {
        const targetUrl = manual ? manualUrl.trim() : (file?.url ?? '');
        if (!targetUrl) {
          throw new Error(
            provider === 'fshare'
              ? 'Enter a valid Fshare file URL.'
              : `No URL available for this ${provider === 'torbox' ? debridProvider : 'torrent'} release.`,
          );
        }
        const result = await downloadStore.addDownload({
          url: targetUrl,
          tmdb: tmdb ?? undefined,
        });
        if (!result.success) throw new Error(result.error || 'Failed to queue download');
        toasts.success('Download queued');
      }
      onSuccess?.();
      onClose();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to queue download';
    } finally {
      submitting = false;
    }
  }
</script>

<Modal {open} onClose={close} size="sm" title={modalTitle} {accent} ariaLabel={modalTitle}>
  <form
    id="provider-grab-form"
    class="grab-body"
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <div class="grab-row">
      <span class="grab-label">Release</span>
      <span class="grab-value mono">{displayTitle}</span>
    </div>

    <div class="grab-badges">
      <Badge
        tone={provider === 'torbox' ? (cached ? 'success' : 'warning') : provider === 'torrent' ? 'info' : 'primary'}
        size="xs"
        text={provider === 'torbox' ? (cached ? `${badgeCode} Instant` : `${badgeCode} Cloud`) : provider.toUpperCase()}
      />
      {#if displaySize > 0}
        <Tag label={formatBytes(displaySize)} variant="format" size="xs" />
      {/if}
      {#if file?.quality}
        <Tag label={String(file.quality).replaceAll('_', ' ')} variant="format" size="xs" />
      {/if}
    </div>

    {#if manual && provider === 'fshare'}
      <label class="manual-field">
        <span class="grab-label">Fshare file URL</span>
        <input
          type="url"
          class="cui-field"
          bind:value={manualUrl}
          placeholder="https://www.fshare.vn/file/..."
          required
          disabled={submitting}
        />
        <span class="grab-hint">Fshare file page only. Direct download links are unsupported.</span>
      </label>
    {:else if file?.url}
      <div class="grab-row">
        <span class="grab-label">URL</span>
        <span class="grab-value mono url">{file.url}</span>
      </div>
    {/if}

    {#if provider === 'torrent'}
      <div class="grab-row">
        <span class="grab-label">Swarm</span>
        <span class="grab-value mono">{file?.seeders ?? 0} seed · {file?.leechers ?? 0} leech</span>
      </div>
    {/if}
    {#if indexer}
      <div class="grab-row">
        <span class="grab-label">Indexer</span>
        <span class="grab-value">{indexer}</span>
      </div>
    {/if}
    {#if infoHash}
      <div class="grab-row">
        <span class="grab-label">Hash</span>
        <span class="grab-value mono hash">{infoHash.slice(0, 20)}…</span>
      </div>
    {/if}

    {#if error}
      <div class="grab-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{error}</span>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <Button variant="ghost" onClick={close} disabled={submitting}>Cancel</Button>
    <Button
      type="submit"
      variant="primary"
      {accent}
      loading={submitting}
      disabled={submitting}
      onClick={() => void submit()}
    >
      <Download size={16} aria-hidden="true" />
      {manual ? 'Add URL' : 'Queue Download'}
    </Button>
  {/snippet}
</Modal>

<style>
  .grab-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .grab-row {
    display: grid;
    grid-template-columns: 76px minmax(0, 1fr);
    gap: var(--cui-space-sm);
    align-items: start;
  }
  .grab-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .grab-value {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .grab-value.mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }
  .grab-value.url {
    color: var(--cui-primary);
  }
  .grab-value.hash {
    color: var(--cui-text-secondary);
  }
  .grab-badges {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .manual-field {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }
  .grab-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .grab-error {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-xs);
  }
</style>
