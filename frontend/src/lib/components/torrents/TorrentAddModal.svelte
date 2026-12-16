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

  // eslint-disable-next-line @typescript-eslint/no-unused-vars -- category/tmdb kept for API compat; v2 create drops them.
  let {
    open,
    onClose,
    onSuccess,
    file = null,
    category: _category = 'other',
    tmdb: _tmdb,
    ongrab,
  }: Props = $props();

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
      const result = await downloadStore.addDownload({ url: targetUrl });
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
        <span class="label">Source</span><span class="value"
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
        <div class="err-msg"><span class="material-icons">error</span> {error}</div>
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
    color: #fff;
  }

  .modal-icon {
    color: var(--color-primary, var(--cui-primary));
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

  .grid-two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.7rem;
  }

  .field {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
  }

  .label {
    width: 70px;
    flex-shrink: 0;
    font-size: 0.68rem;
    font-weight: 800;
    color: #64748b;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding-top: 0.1rem;
  }

  .value {
    flex: 1;
    font-size: 0.82rem;
    color: #ffffffd9;
    word-break: break-all;
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 0.72rem;
  }

  .hash {
    color: #ffffff80;
  }

  .checks {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.45rem;
    color: #cbd5e1;
  }

  .checks label {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    color: #cbd5e1;
  }

  .stack {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .stack span {
    color: #94a3b8;
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .dropzone {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.3rem;
    min-height: 88px;
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 28%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 4%, transparent);
    color: #cbd5e1;
    border-radius: 12px;
    cursor: pointer;
  }

  .dropzone.dragging {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .close-btn {
    background: none;
    border: 0;
    color: #94a3b8;
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
  }

  .close-btn:hover {
    color: var(--color-primary, var(--cui-primary));
  }

  input,
  textarea {
    background: #00000047;
    border: 1px solid var(--cui-glass-border);
    border-radius: 10px;
    color: #fff;
    padding: 0.55rem 0.75rem;
  }

  .checks input,
  input[type='file'] {
    min-width: auto;
    padding: 0;
  }

  textarea {
    resize: vertical;
  }

  .err-msg {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.8rem;
    background: #ef44441a;
    border: 1px solid rgba(239, 68, 68, 0.3);
    border-radius: 10px;
    color: #ef4444;
    font-size: 0.82rem;
  }

  .err-msg .material-icons {
    font-size: 1.1rem;
  }

  @media (max-width: 720px) {
    .grid-two,
    .checks {
      grid-template-columns: 1fr;
    }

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
