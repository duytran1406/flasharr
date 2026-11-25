<script lang="ts">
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

<Modal {open} onClose={close} maxWidth="500px" ariaLabel="Add TorBox download">
  {#snippet header()}
    <span class="material-icons modal-icon">bolt</span>
    <h2 class="modal-title">Add TorBox Download</h2>
    <button class="close-btn" aria-label="Close" onclick={close}
      ><span class="material-icons">close</span></button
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
      <div class="err-msg"><span class="material-icons">error</span> {error}</div>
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
    color: #94a3b8;
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .hint {
    margin: -0.35rem 0 0.2rem;
    color: #94a3b8;
    font-size: 0.72rem;
    line-height: 1.4;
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
    color: #fff;
  }
  input,
  select {
    background: #00000047;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 10px;
    color: #fff;
    padding: 0.55rem 0.75rem;
  }
  .err-msg {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.8rem;
    background: #ef44441a;
    border: 1px solid rgba(239, 68, 68, 0.3);
    border-radius: 8px;
    color: #ef4444;
    font-size: 0.82rem;
  }
</style>
