<script lang="ts">
  /* eslint-disable @typescript-eslint/no-explicit-any -- file/tmdb props carry loosely-typed search results */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import {
    formatDebridBadgeCode,
    isOpaquePluginUuid,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';

  interface Props {
    open: boolean;
    file: any;
    onClose: () => void;
    onSuccess?: () => void;
    tmdb?: any;
    category?: string;
    /** v2: grab callback from SmartSearchModal; when present, search results are grabbed via the session. */
    ongrab?: (file: any) => Promise<{ duplicate: boolean }>;
  }

  let { open, file, onClose, onSuccess, tmdb, ongrab }: Props = $props();

  let submitting = $state(false);
  let error = $state('');

  function formatSize(bytes: number): string {
    if (!bytes) return '';
    const k = 1024;
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + units[i];
  }

  function cleanOriginLabel(raw?: string | null): string | null {
    if (!raw) return null;
    const cleaned = raw
      .split(',')
      .map((item) => item.trim())
      .filter((item) => item.length > 0 && !isOpaquePluginUuid(item));
    return cleaned.length > 0 ? cleaned.join(' · ') : null;
  }

  const rawTitle = $derived(String(file?.raw_title ?? file?.name ?? ''));
  const streamMeta = $derived(
    parseDebridStreamMeta(
      rawTitle,
      String(file?.origin_provider ?? file?.originProvider ?? file?.provider ?? ''),
    ),
  );

  const cached = $derived(
    file?.cached === true ||
      file?.availability === 'cached' ||
      file?.debrid_cache_state === 'instant' ||
      streamMeta.debridCacheState === 'instant',
  );

  const resolvedProvider = $derived(
    file?.debrid_provider ??
      normalizeDebridProviderName(
        file?.origin_provider ?? file?.originProvider ?? file?.provider,
      ) ??
      streamMeta.debridProvider ??
      'TorBox',
  );

  const badgeCode = $derived(
    file?.debrid_badge ?? formatDebridBadgeCode(resolvedProvider, cached ? 'instant' : 'download'),
  );

  const cleanFilename = $derived(streamMeta.cleanTitle || file?.name || 'Unnamed stream');
  const effectiveSize = $derived(formatSize(file?.size ?? streamMeta.extractedSizeBytes ?? 0));

  const resolvedIndexer = $derived.by(() => {
    const base = cleanOriginLabel(
      file?.origin_indexer ?? file?.originIndexer ?? file?.indexer ?? null,
    );
    const extracted = file?.extracted_indexer ?? streamMeta.extractedIndexer;
    if (base && extracted && !base.toLowerCase().includes(extracted.toLowerCase())) {
      return `${base} · ${extracted}`;
    }
    return base ?? extracted ?? null;
  });

  async function submit() {
    error = '';
    submitting = true;
    try {
      if (ongrab) {
        const res = await ongrab(file);
        if (res.duplicate) {
          toasts.info('Already in download queue');
        } else {
          toasts.success(`${resolvedProvider} download queued`);
        }
      } else {
        const targetUrl = file?.url;
        if (!targetUrl) throw new Error(`No URL available for this ${resolvedProvider} file`);
        const result = await downloadStore.addDownload({ url: targetUrl, tmdb });
        if (!result.success) {
          throw new Error(result.error || `Failed to queue ${resolvedProvider} download`);
        }
        toasts.success(`${resolvedProvider} download queued`);
      }
      onSuccess?.();
      onClose();
    } catch (err: any) {
      error = err.message ?? `Failed to queue ${resolvedProvider} download`;
    } finally {
      submitting = false;
    }
  }

  function close() {
    if (submitting) return;
    error = '';
    onClose();
  }
</script>

<Modal
  {open}
  onClose={close}
  maxWidth="500px"
  accent="var(--cui-secondary)"
  ariaLabel="Add TorBox download"
>
  {#snippet header()}
    <div class="header-title-cluster">
      <span class="material-icons modal-icon" aria-hidden="true">bolt</span>
      <h2 class="modal-title">Queue {resolvedProvider} Stream</h2>
    </div>
    <button type="button" class="close-btn" onclick={close} aria-label="Close">
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  {#if file}
    <div class="confirm-body">
      <div class="release-preview" class:is-cached={cached}>
        <div class="preview-badges">
          <Badge
            text={cached ? `⚡ ${resolvedProvider} Instant` : `☁️ ${resolvedProvider} Cloud`}
            variant={cached ? 'success' : 'info'}
            size="sm"
          />
          {#if badgeCode}
            <span class="code-chip" class:instant={cached}>{badgeCode}</span>
          {/if}
          {#if effectiveSize}
            <span class="size-chip">{effectiveSize}</span>
          {/if}
        </div>

        <p class="clean-filename">{cleanFilename}</p>

        {#if streamMeta.structuredTags.length > 0}
          <div class="traits-row">
            {#each streamMeta.structuredTags as tag (tag.label)}
              <span
                class="trait-pill"
                class:hdr={tag.category === 'hdr'}
                class:lang={tag.category === 'language'}
                class:res={tag.category === 'resolution'}
              >
                {tag.label}
              </span>
            {/each}
          </div>
        {/if}
      </div>

      <div class="route-summary">
        <div class="route-item">
          <span class="label">Source Route</span>
          <strong class="value">
            {resolvedProvider}{resolvedIndexer ? ` · ${resolvedIndexer}` : ''}
          </strong>
        </div>
        <div class="route-item">
          <span class="label">Engine Path</span>
          <strong class="value">
            {cached ? '1..16-Worker Segmented HTTPS' : 'Cloud Fetch → Direct HTTPS'}
          </strong>
        </div>
      </div>

      {#if error}
        <div class="err-msg" role="alert">
          <span class="material-icons" aria-hidden="true">error</span>
          <span>{error}</span>
        </div>
      {/if}

      <div class="actions">
        <Button variant="ghost" size="md" onclick={close} disabled={submitting}>Cancel</Button>
        <Button
          size="md"
          variant="primary"
          icon={submitting ? 'sync' : 'bolt'}
          loading={submitting}
          onclick={submit}
          disabled={submitting}
        >
          {#if submitting}
            Queueing…
          {:else if cached}
            Download Instant ({badgeCode ?? resolvedProvider})
          {:else}
            Download via {resolvedProvider}
          {/if}
        </Button>
      </div>
    </div>
  {/if}
</Modal>

<style>
  .header-title-cluster {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .modal-icon {
    color: var(--cui-secondary);
    font-size: 1.2rem;
  }

  .modal-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .close-btn {
    background: none;
    border: none;
    color: var(--cui-text-secondary);
    cursor: pointer;
    display: flex;
    align-items: center;
    padding: 0.25rem;
    border-radius: var(--cui-radius-sm, 6px);
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .confirm-body {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .release-preview {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.85rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-1);
  }

  .release-preview.is-cached {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }

  .preview-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .code-chip,
  .size-chip {
    padding: 0.16rem 0.48rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font: 800 0.66rem/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .code-chip.instant {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 34%, var(--cui-glass-border));
  }

  .size-chip {
    margin-left: auto;
    color: var(--cui-primary);
  }

  .clean-filename {
    margin: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    font-weight: 700;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .traits-row {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .trait-pill {
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font: 700 0.62rem/1.25 var(--cui-font-mono);
  }

  .trait-pill.res {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
  }

  .trait-pill.hdr {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
  }

  .trait-pill.lang {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
  }

  .route-summary {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
  }

  .route-item {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.16rem;
    padding: 0.5rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
  }

  .label {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .value {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .err-msg {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.8rem;
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 30%, transparent);
    border-radius: var(--cui-radius-md);
    color: var(--cui-danger);
    font-size: 0.82rem;
  }

  .err-msg .material-icons {
    font-size: 1.1rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.65rem;
    margin-top: 0.25rem;
  }

  @media (max-width: 480px) {
    .route-summary {
      grid-template-columns: 1fr;
    }

    .actions {
      flex-direction: column-reverse;
    }
  }
</style>
