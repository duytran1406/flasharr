<script lang="ts">
  import { FolderSync, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    onclose: () => void;
    /** Starts the refresh; resolves to an error message, or nothing on success. */
    onsubmit: (url: string) => Promise<string | null | undefined> | string | null | undefined;
  }

  let { open, onclose, onsubmit }: Props = $props();

  let url = $state('');
  let submitting = $state(false);
  let error = $state('');

  async function submit() {
    if (submitting) return;
    const value = url.trim();
    try {
      const parsed = new URL(value);
      if (
        parsed.protocol !== 'https:' ||
        !['fshare.vn', 'www.fshare.vn'].includes(parsed.hostname) ||
        !parsed.pathname.startsWith('/folder/')
      ) {
        error = 'Enter an HTTPS Fshare folder URL.';
        return;
      }
    } catch {
      error = 'Enter a valid Fshare folder URL.';
      return;
    }
    submitting = true;
    error = (await onsubmit(value)) ?? '';
    submitting = false;
  }
</script>

<Modal {open} onClose={onclose} maxWidth="520px" ariaLabel="Refresh one Fshare folder">
  {#snippet header()}
    <div class="title">
      <FolderSync size={16} aria-hidden="true" />
      <div><b>REFRESH ONE FOLDER</b><small>Updates only this folder’s cached subtree.</small></div>
    </div>
    <button class="close-btn" onclick={onclose} aria-label="Close"
      ><X size={18} aria-hidden="true" /></button
    >
  {/snippet}

  <form
    class="content"
    onsubmit={(event) => {
      event.preventDefault();
      submit();
    }}
  >
    <label for="folder-refresh-url">Fshare folder URL</label>
    <input
      id="folder-refresh-url"
      bind:value={url}
      placeholder="https://www.fshare.vn/folder/..."
      disabled={submitting}
    />
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <p>Existing cache entries outside this folder remain unchanged.</p>
    <div class="actions">
      <Button variant="ghost" size="sm" onclick={onclose} disabled={submitting}>CANCEL</Button>
      <Button variant="primary" size="sm" type="submit" loading={submitting} disabled={submitting}>
        REFRESH
      </Button>
    </div>
  </form>
</Modal>

<style>
  .title {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    color: var(--cui-text-primary);
  }

  .title > :global(svg) {
    color: var(--cui-primary);
  }

  .title b {
    display: block;
    font-family: var(--cui-font-mono);
    letter-spacing: 0.1em;
    font-size: 0.8rem;
  }

  .title small {
    display: block;
    margin-top: 0.15rem;
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
  }

  .content {
    display: grid;
    gap: 0.7rem;
    color: var(--cui-text-primary);
  }

  label {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  input {
    width: 100%;
    min-height: var(--cui-touch-min);
    box-sizing: border-box;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.65rem 0.75rem;
    font: var(--cui-text-sm) var(--cui-font-mono);
  }

  input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .content p {
    margin: 0;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
  }

  .error {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger) !important;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.4rem;
  }
</style>
