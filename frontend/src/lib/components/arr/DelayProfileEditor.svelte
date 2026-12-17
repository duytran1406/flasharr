<script lang="ts">
  /**
   * Inline editor for delay profiles (M7-14). Saves through the arr config
   * API; a zero id creates a new profile (the backend chooses POST vs PUT).
   */
  import { Badge, Button } from '@media-set/core-ui';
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
    <Button variant="primary" size="sm" icon="add" onclick={startNew}>Add Profile</Button>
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
        <span>Name</span>
        <input bind:value={editing.name} placeholder="Profile name" />
      </label>
      <label>
        <span>Delay (seconds)</span>
        <input class="mono-input" type="number" min="0" bind:value={editing.delay_seconds} />
      </label>
      <label>
        <span>Preferred protocol</span>
        <select bind:value={editing.preferred_protocol}>
          <option value="usenet">Usenet</option>
          <option value="torrent">Torrent</option>
        </select>
      </label>
      <div class="form-actions">
        <Button type="submit" variant="primary" size="sm" icon="check">Save</Button>
        <Button variant="ghost" size="sm" onclick={cancel}>Cancel</Button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each profiles as profile (profile.id)}
      <li>
        <span class="info">
          <strong>{profile.name}</strong>
          <span class="meta-row">
            <span class="meta">{profile.delay_seconds}s</span>
            <Badge variant="default" size="xs">{profile.preferred_protocol}</Badge>
          </span>
        </span>
        <div class="row-actions">
          <Button variant="ghost" size="sm" icon="edit" onclick={() => startEdit(profile)}>
            Edit
          </Button>
          <Button
            variant="danger"
            size="sm"
            icon="delete_outline"
            onclick={() => onRemove(profile.id)}
          >
            Remove
          </Button>
        </div>
      </li>
    {/each}
    {#if profiles.length === 0}
      <li class="empty">No delay profiles configured.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }
  .edit-form {
    display: grid;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-heavy);
  }
  .edit-form label {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }
  .edit-form label span {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .edit-form input,
  .edit-form select {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .edit-form select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }
  .edit-form input.mono-input {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .edit-form input:focus,
  .edit-form select:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass);
    color: var(--cui-text-primary);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .meta-row {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .meta {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .row-actions,
  .form-actions {
    display: flex;
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }
</style>
