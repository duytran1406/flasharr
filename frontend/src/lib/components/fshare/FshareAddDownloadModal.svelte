<script lang="ts">
  /* eslint-disable @typescript-eslint/no-explicit-any -- file/tmdb props carry loosely-typed search results */
  import { Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { downloadStore } from '$lib/stores/downloads.svelte';

  interface Props {
    open: boolean;
    /** Search result to queue; in manual mode only its `name` is used. */
    file: any;
    onClose: () => void;
    onSuccess?: () => void;
    tmdb?: any;
    category?: string;
    /** Manual mode asks for an Fshare file page URL instead of using the result's URL. */
    manual?: boolean;
    /** v2: grab callback from SmartSearchModal; when present, search results are grabbed via the session. */
    ongrab?: (file: any) => Promise<{ duplicate: boolean }>;
  }

  let {
    open,
    file,
    onClose,
    onSuccess,
    tmdb: _tmdb,
    category: _category = 'other',
    manual = false,
    ongrab,
  }: Props = $props();
  const _compat = () => [_tmdb, _category];
  void _compat;

  let filenameOverride = $state('');
  let manualUrl = $state('');
  let submitting = $state(false);
  let error = $state('');

  async function submit() {
    error = '';
    submitting = true;
    try {
      if (ongrab) {
        // v2 smart-search flow: grab via the search session (candidate = download_ref).
        const res = await ongrab(file);
        if (res.duplicate) {
          toasts.info('Already in download queue');
        } else {
          toasts.success('Download added');
        }
      } else {
        // Manual flow: real http(s) URL through acquisitions API.
        // Legacy fields (filenameOverride, category, tmdb, buildFshareDownloadPayload) have no v2 create equivalent — dropped.
        const targetUrl = manual ? manualUrl.trim() : (file?.url ?? '');
        if (!targetUrl) throw new Error('No URL available for this Fshare file');
        const result = await downloadStore.addDownload({ url: targetUrl, tmdb: _tmdb });
        if (!result.success) throw new Error(result.error || 'Failed to add download');
      }
      filenameOverride = '';
      manualUrl = '';
      onSuccess?.();
      onClose();
    } catch (err: any) {
      error = err.message ?? 'Failed to add download';
    } finally {
      submitting = false;
    }
  }

  function close() {
    if (submitting) return;
    filenameOverride = '';
    manualUrl = '';
    error = '';
    onClose();
  }
</script>

<Modal {open} onClose={close} maxWidth="480px" ariaLabel="Add Fshare download">
  {#snippet header()}
    <span class="material-icons modal-icon">cloud_download</span>
    <h2 class="modal-title">{manual ? 'Add Fshare URL' : 'Add Fshare Download'}</h2>
    <button class="close-btn" onclick={close} aria-label="Close">
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  <form
    class="form-body"
    onsubmit={(event) => {
      event.preventDefault();
      submit();
    }}
  >
    <div class="field">
      <span class="field-label">File</span>
      <span class="field-value mono">{file?.name ?? '--'}</span>
    </div>

    {#if manual}
      <div class="field-group">
        <label for="fshare-manual-url" class="field-label">Fshare file URL</label>
        <input
          id="fshare-manual-url"
          type="url"
          bind:value={manualUrl}
          placeholder="https://www.fshare.vn/file/..."
          required
          disabled={submitting}
        />
        <span class="hint">Fshare file page only. Direct download links are unsupported.</span>
      </div>
    {:else if file?.url}
      <div class="field">
        <span class="field-label">URL</span>
        <span class="field-value mono url-val">{file.url}</span>
      </div>
    {/if}

    <div class="field-group">
      <label for="fshare-filename" class="field-label">Filename override</label>
      <input
        id="fshare-filename"
        type="text"
        bind:value={filenameOverride}
        placeholder={file?.name ?? 'Leave empty for original'}
        disabled={submitting}
      />
      <span class="hint">Optional. Defaults to original filename.</span>
    </div>

    {#if error}
      <div class="err-msg" role="alert">
        <span class="material-icons">error</span>
        {error}
      </div>
    {/if}

    <div class="actions">
      <Button variant="ghost" size="md" type="button" onclick={close} disabled={submitting}
        >Cancel</Button
      >
      <Button
        size="md"
        icon={submitting ? 'sync' : 'download'}
        loading={submitting}
        type="submit"
        disabled={submitting}
      >
        {submitting ? 'Adding…' : 'Add Download'}
      </Button>
    </div>
  </form>
</Modal>

<style>
  .modal-icon {
    color: var(--cui-primary);
    font-size: var(--cui-text-xl);
  }

  .modal-title {
    margin: 0;
    font-size: var(--cui-text-base);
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

  .form-body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .field {
    display: flex;
    gap: 0.75rem;
    align-items: flex-start;
  }

  .field-label {
    width: 80px;
    flex-shrink: 0;
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding-top: 0.1rem;
  }

  .field-value {
    flex: 1;
    font-size: 0.82rem;
    color: var(--cui-text-primary);
    word-break: break-all;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
  }

  .url-val {
    color: var(--cui-primary);
    font-size: 0.7rem;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  input {
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    color: var(--cui-text-primary);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    font-size: var(--cui-text-sm);
    font-family: var(--cui-font-mono);
  }

  input:focus-visible {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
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
