<script lang="ts">
  /**
   * Inline editor for delay profiles (M7-14). Saves through the arr config
   * API; a zero id creates a new profile (the backend chooses POST vs PUT).
   */
  import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';

  interface Props {
    profiles: DelayProfileDto[];
    onSave: (profile: DelayProfileDto) => void;
    onRemove: (id: number) => void;
  }

  let { profiles, onSave, onRemove }: Props = $props();

  const blank = (): DelayProfileDto => ({
    id: 0,
    name: '',
    delay_seconds: 0,
    preferred_protocol: 'usenet',
  });

  let editing = $state<DelayProfileDto | null>(null);

  function startNew(): void {
    editing = blank();
  }

  function startEdit(profile: DelayProfileDto): void {
    editing = { ...profile };
  }

  function cancel(): void {
    editing = null;
  }

  function submit(): void {
    if (!editing || !editing.name.trim()) return;
    onSave({
      ...editing,
      name: editing.name.trim(),
      delay_seconds: Math.max(0, Math.floor(editing.delay_seconds)),
    });
    cancel();
  }
</script>

<section class="panel">
  <header>
    <h3>Delay Profiles</h3>
    <button onclick={startNew}>Add profile</button>
  </header>

  {#if editing}
    <form
      class="edit-form"
      onsubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <label>
        Name
        <input bind:value={editing.name} placeholder="profile name" />
      </label>
      <label>
        Delay (seconds)
        <input type="number" min="0" bind:value={editing.delay_seconds} />
      </label>
      <label>
        Preferred protocol
        <select bind:value={editing.preferred_protocol}>
          <option value="usenet">Usenet</option>
          <option value="torrent">Torrent</option>
        </select>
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
        <span class="info">
          <strong>{profile.name}</strong>
          <span class="meta">{profile.delay_seconds}s · {profile.preferred_protocol}</span>
        </span>
        <div class="row-actions">
          <button onclick={() => startEdit(profile)}>Edit</button>
          <button class="danger" onclick={() => onRemove(profile.id)}>Remove</button>
        </div>
      </li>
    {/each}
    {#if profiles.length === 0}
      <li class="empty">No delay profiles.</li>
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
  .edit-form input,
  .edit-form select {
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
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-light);
    color: var(--cui-text-primary);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-secondary);
    font-style: italic;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }
  .meta {
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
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
