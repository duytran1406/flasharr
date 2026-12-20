<script lang="ts">
  /* eslint-disable @typescript-eslint/no-explicit-any -- file/tmdb props carry loosely-typed search results */
  import { Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { downloadStore } from '$lib/stores/downloads.svelte';

  /**
   * Torrent intake: `file` is a torrent search result. When `ongrab` is
   *   provided, the search session grabs it; otherwise downloadStore.addDownload
   *   handles it through the native engine.
   */
  interface Props {
    open: boolean;
    onClose: () => void;
    onSuccess?: () => void;
    /** Torrent search result to queue (snake_case or camelCase fields). */
    file?: Record<string, any> | null;
    category?: string;
    /** TMDB metadata forwarded with the queued download (v2: dropped from payload). */
    tmdb?: Record<string, any> | null;
    /** v2: grab callback from SmartSearchModal; when present, search results are grabbed via the session. */
    ongrab?: (file: any) => Promise<{ duplicate: boolean }>;
  }

  let {
    open,
    onClose,
    onSuccess,
    file = null,
    category: _category = 'other',
    tmdb: _tmdb,
    ongrab,
  }: Props = $props();
  const _compat = () => [_category, _tmdb];
  void _compat;

  let submitting = $state(false);
  let error = $state('');

  const isQueue = $derived(!!file);
  const infoHash = $derived(file?.info_hash ?? file?.infoHash);
  const indexer = $derived(file?.indexer ?? file?.origin_indexer ?? file?.originIndexer);
  // Legacy queue payload fields (tmdb, seeders, info_hash, strategy, source, provider…) have no v2 create equivalent — dropped.

  function close() {
    if (submitting) return;
    error = '';
    onClose();
  }

  async function queueDownload() {
    if (ongrab) {
      // v2 smart-search flow: grab via the search session (candidate = download_ref).
      const res = await ongrab(file);
      if (res.duplicate) {
        toasts.info('Already in download queue');
      } else {
        toasts.success('Torrent queued');
      }
    } else {
      // Manual flow: post URL or magnet through acquisitions API.
      // Legacy payload fields (tmdb, seeders, info_hash, strategy, source, provider…) have no v2 create equivalent — dropped.
      const targetUrl = file?.url;
      if (!targetUrl) throw new Error('No URL available for this torrent');
      const result = await downloadStore.addDownload({ url: targetUrl, tmdb: _tmdb ?? undefined });
      if (!result.success) throw new Error(result.error || 'Failed to queue torrent');
      toasts.success('Torrent queued');
    }
    onSuccess?.();
  }

  function failureMessage() {
    return 'Failed to queue torrent';
  }

  async function submit() {
    error = '';
    submitting = true;
    try {
      if (!isQueue) return;
      await queueDownload();
      error = '';
      onClose();
    } catch (err: any) {
      error = err?.message || failureMessage();
    } finally {
      submitting = false;
    }
  }
</script>

<Modal {open} onClose={close} ariaLabel="Queue torrent download" maxWidth="480px">
  {#snippet header()}
    <span class="modal-icon material-icons">download</span>
    <h2 class="modal-title">Queue torrent</h2>
    <button class="close-btn" aria-label="Close" onclick={close}
      ><span class="material-icons">close</span></button
    >
  {/snippet}

  {#if isQueue && file}
    <div class="form-grid">
      <div class="field">
        <span class="label">File</span><span class="value mono">{file.name}</span>
      </div>
      <div class="field">
        <span class="label">Source</span><span class="value mono tabular"
          >torrent · {file.seeders ?? 0} seed · {file.leechers ?? 0} leech</span
        >
      </div>
      {#if infoHash}
        <div class="field">
          <span class="label">Hash</span><span class="value mono hash"
            >{infoHash.slice(0, 16)}…</span
          >
        </div>
      {/if}
      {#if indexer}
        <div class="field">
          <span class="label">Indexer</span><span class="value">{indexer}</span>
        </div>
      {/if}
      {#if error}
        <div class="err-msg" role="alert"><span class="material-icons">error</span> {error}</div>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={close} disabled={submitting}>Cancel</Button>
      <Button variant="primary" onclick={submit} disabled={submitting} loading={submitting}
        >{submitting ? 'Queueing…' : 'Queue torrent'}</Button
      >
    </div>
  {/snippet}
</Modal>

<style>
  .modal-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-primary);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
    padding-bottom: env(safe-area-inset-bottom);
  }

  .form-grid {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .field {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
  }

  .label {
    width: 70px;
    flex-shrink: 0;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding-top: 0.1rem;
  }

  .value {
    flex: 1;
    font-size: 0.82rem;
    color: var(--cui-text-primary);
    word-break: break-all;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .tabular {
    font-variant-numeric: tabular-nums;
  }

  .hash {
    color: var(--cui-text-secondary);
  }

  .close-btn {
    background: none;
    border: 0;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
  }

  .close-btn:hover {
    color: var(--cui-primary);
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

  @media (max-width: 720px) {
    .field {
      flex-direction: column;
      gap: 0.35rem;
    }

    .label {
      width: auto;
    }

    .modal-actions {
      flex-direction: column-reverse;
    }

    .modal-actions :global(button) {
      width: 100%;
    }
  }
</style>
