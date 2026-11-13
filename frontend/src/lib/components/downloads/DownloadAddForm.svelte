<script lang="ts">
  /**
   * Adds a download from a pasted link (task M2-8). The server decides which
   * accounts can fetch it; this form only sends the link.
   */
  interface Props {
    onAdd: (url: string) => void;
  }

  let { onAdd }: Props = $props();

  let url = $state('');
  let submitting = $state(false);

  function submit(): void {
    const trimmed = url.trim();
    if (!trimmed || submitting) return;
    submitting = true;
    onAdd(trimmed);
    url = '';
    submitting = false;
  }
</script>

<form class="add" onsubmit={(event) => { event.preventDefault(); submit(); }}>
  <label class="field">
    <span class="sr-only">Link to download</span>
    <input
      type="url"
      placeholder="Paste a file link"
      bind:value={url}
      required
      autocomplete="off"
    />
  </label>
  <button type="submit" disabled={!url.trim() || submitting}>Add</button>
</form>

<style>
  .add {
    display: flex;
    gap: 0.5rem;
    flex: 1;
    min-width: 16rem;
  }

  .field {
    flex: 1;
  }

  input {
    width: 100%;
    box-sizing: border-box;
    padding: 0.45rem 0.6rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
    color: var(--cui-text-primary);
    font-size: 0.85rem;
  }

  button {
    padding: 0.45rem 1rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-primary);
    background: var(--cui-primary);
    color: #06121a;
    font-size: 0.85rem;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
  }
</style>
