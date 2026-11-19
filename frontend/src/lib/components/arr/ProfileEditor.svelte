<script lang="ts">
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';

  interface Props {
    profiles: QualityProfileDto[];
    onSave: (profile: QualityProfileDto) => void;
    onRemove: (id: number) => void;
  }

  let { profiles, onSave, onRemove }: Props = $props();

  let editingId = $state<number | null>(null);
  let draftName = $state('');
  let draftItems = $state('');

  function startNew(): void {
    editingId = 0;
    draftName = '';
    draftItems = '';
  }

  function startEdit(profile: QualityProfileDto): void {
    editingId = profile.id;
    draftName = profile.name;
    draftItems = profile.items.join(', ');
  }

  function cancel(): void {
    editingId = null;
    draftName = '';
    draftItems = '';
  }

  function submit(): void {
    const items = draftItems
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    if (!draftName.trim()) return;
    onSave({
      id: editingId ?? 0,
      name: draftName.trim(),
      items,
    });
    cancel();
  }
</script>

<section class="panel">
  <header>
    <h3>Quality Profiles</h3>
    <button onclick={startNew}>Add profile</button>
  </header>

  {#if editingId !== null}
    <form class="edit-form" onsubmit={(e) => { e.preventDefault(); submit(); }}>
      <label>
        Name
        <input bind:value={draftName} placeholder="Profile name" />
      </label>
      <label>
        Qualities (comma-separated)
        <input bind:value={draftItems} placeholder="e.g. HDTV-720p, Bluray-1080p" />
      </label>
      <div class="form-actions">
        <button type="submit">Save</button>
        <button type="button" onclick={cancel}>Cancel</button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each profiles as profile (profile.id)}
      <li>
        <div class="row-main">
          <strong>{profile.name}</strong>
          <span class="items">{profile.items.join(', ')}</span>
        </div>
        <div class="row-actions">
          <button onclick={() => startEdit(profile)}>Edit</button>
          <button class="danger" onclick={() => onRemove(profile.id)}>Remove</button>
        </div>
      </li>
    {/each}
    {#if profiles.length === 0}
      <li class="empty">No quality profiles.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
    color: var(--cui-text-primary);
  }
  .edit-form {
    display: grid;
    gap: 0.75rem;
    padding: 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-heavy);
  }
  .edit-form label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .edit-form input {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font: inherit;
    text-transform: none;
    letter-spacing: normal;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-light);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-secondary);
    font-style: italic;
  }
  .row-main {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }
  .items {
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-actions {
    display: flex;
    gap: 0.35rem;
    flex-shrink: 0;
  }
  button {
    min-height: var(--cui-touch-min);
    padding: 0.25rem 0.6rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
    font: inherit;
  }
  button.danger {
    color: var(--cui-danger);
  }
  .form-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
