<script lang="ts">
  /* eslint-disable @typescript-eslint/no-explicit-any -- file/tmdb props carry loosely-typed search results */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { downloadStore } from '$lib/stores/downloads.svelte';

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

  // eslint-disable-next-line @typescript-eslint/no-unused-vars -- tmdb kept for API compat; v2 create drops it.
  let { open, file, onClose, onSuccess, tmdb: _tmdb, category = 'other', ongrab }: Props = $props();

  let submitting = $state(false);
  let error = $state('');

  const cached = $derived(file?.cached === true);
  const provider = $derived(file?.origin_provider ?? file?.originProvider ?? 'TorBox');
  const indexer = $derived(file?.origin_indexer ?? file?.originIndexer ?? file?.indexer);

  async function submit() {
    error = '';
    submitting = true;
    try {
      if (ongrab) {
        // v2 smart-search flow: grab via the search session.
        const res = await ongrab(file);
        if (res.duplicate) {
          toasts.info('Already in download queue');
        } else {
          toasts.success('TorBox download queued');
        }
      } else {
        // Manual flow: post URL through acquisitions API.
        // Legacy payload fields (tmdb, seeders, info_hash, file_idx, strategy, source, provider…) have no v2 create equivalent — dropped.
        const targetUrl = file?.url;
        if (!targetUrl) throw new Error('No URL available for this TorBox file');
        const result = await downloadStore.addDownload({ url: targetUrl });
        if (!result.success) throw new Error(result.error || 'Failed to queue TorBox download');
        toasts.success('TorBox download queued');
      }
      onSuccess?.();
      onClose();
    } catch (err: any) {
      error = err.message ?? 'Failed to queue TorBox download';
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
  maxWidth="480px"
  accent="var(--cui-accent)"
  ariaLabel="Add TorBox download"
>
  {#snippet header()}
    <span class="material-icons modal-icon">bolt</span>
    <h2 class="modal-title">Add TorBox Download</h2>
    <button class="close-btn" onclick={close} aria-label="Close">
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  {#if file}
    <div class="confirm-body">
      <div class="field">
        <span class="label">File</span>
        <span class="value mono">{file.name}</span>
      </div>
      <div class="field">
        <span class="label">Status</span>
        <Badge
          text={cached ? 'CACHED' : 'DIRECT'}
          variant={cached ? 'success' : 'source'}
          size="sm"
        />
      </div>
      <div class="field">
        <span class="label">Via</span>
        <span class="value">{provider}{indexer ? ` · ${indexer}` : ''}</span>
      </div>
      {#if error}
        <div class="err-msg" role="alert">
          <span class="material-icons">error</span>
          {error}
        </div>
      {/if}
      <div class="actions">
        <Button variant="ghost" size="md" onclick={close} disabled={submitting}>Cancel</Button>
        <Button
          size="md"
          icon={submitting ? 'sync' : 'bolt'}
          loading={submitting}
          onclick={submit}
          disabled={submitting}
        >
          {#if submitting}
            Queueing…
          {:else if cached}
            Download (Cached)
          {:else}
            Download via TorBox
          {/if}
        </Button>
      </div>
    </div>
  {/if}
</Modal>

<style>
  .modal-icon {
    color: var(--cui-accent);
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
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
  }

  .confirm-body {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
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
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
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
    gap: 0.75rem;
    margin-top: 0.25rem;
  }
</style>
