<script lang="ts">
  import { CircleAlert, X, Zap } from 'lucide-svelte';
  import { Modal, Button } from '@media-set/core-ui';
  import { downloadStore } from '$lib/stores/downloads.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }

  let { open, onClose }: Props = $props();

  let downloadRef = $state('');
  let url = $state('');
  let filename = $state('');
  let category = $state('other');
  let error = $state('');
  let submitting = $state(false);

  function reset() {
    downloadRef = '';
    url = '';
    filename = '';
    category = 'other';
    error = '';
  }

  function close() {
    if (submitting) return;
    reset();
    onClose();
  }

  async function submit() {
    error = '';
    const target = url.trim() || downloadRef.trim();
    if (!target) {
      error = 'Download ref or URL required';
      return;
    }
    submitting = true;
    try {
      // v2: TorboxManualAddModal posts a user-pasted URL through the acquisitions API.
      // Legacy fields (download_ref, filename, category, source, provider) have no v2 equivalent — dropped.
      const result = await downloadStore.addDownload({ url: target });
      if (!result.success) throw new Error(result.error || 'Failed to queue TorBox download');
      close();
    } catch (err) {
      error = (err as Error).message ?? 'Failed to queue TorBox download';
    } finally {
      submitting = false;
    }
  }
</script>

<Modal
  {open}
  onClose={close}
  maxWidth="500px"
  accent="var(--cui-primary)"
  ariaLabel="Add TorBox download"
>
  {#snippet header()}
    <span class="modal-icon"><Zap size={18} aria-hidden="true" /></span>
    <h2 class="modal-title">Add TorBox Download</h2>
    <button class="close-btn" aria-label="Close" onclick={close}
      ><X size={18} aria-hidden="true" /></button
    >
  {/snippet}

  <div class="form-grid">
    <label class="stack"
      ><span>Download ref</span><input
        bind:value={downloadRef}
        placeholder="TorBox ref id"
      /></label
    ><label class="stack"
      ><span>or TorBox URL</span><input bind:value={url} placeholder="https://..." /></label
    >
    <p class="hint">Use this for TorBox refs/cached links. Raw magnets belong in Torrent.</p>
    <label class="stack"
      ><span>Filename</span><input bind:value={filename} placeholder="Optional" /></label
    ><label class="stack"
      ><span>Category</span><select bind:value={category}
        ><option value="other">Other</option><option value="movies">Movies</option><option
          value="tv">TV Shows</option
        ></select
      ></label
    >{#if error}
      <div class="err-msg" role="alert"><CircleAlert size={16} aria-hidden="true" /> {error}</div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={close} disabled={submitting}>Cancel</Button><Button
        variant="primary"
        onclick={submit}
        disabled={submitting || (!downloadRef.trim() && !url.trim())}
        loading={submitting}>Queue TorBox</Button
      >
    </div>
  {/snippet}
</Modal>

<style>
  .modal-title {
    margin: 0;
    font: 600 var(--cui-text-lg)/1.2 var(--cui-font-heading);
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
  }
  .form-grid {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .stack span {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .hint {
    margin: -0.35rem 0 0.2rem;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }
  .close-btn {
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    justify-content: center;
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
    color: var(--cui-text-primary);
  }
  input,
  select {
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-base);
  }
  input:focus,
  select:focus {
    outline: none;
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 0 0 2px var(--cui-input-focus);
  }
  select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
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
</style>
