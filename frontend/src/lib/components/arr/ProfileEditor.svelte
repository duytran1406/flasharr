<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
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
    <Button variant="primary" size="sm" icon="add" onclick={startNew}>Add Profile</Button>
  </header>

  {#if editingId !== null}
    <form
      class="edit-form"
      onsubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <label>
        <span>Name</span>
        <input bind:value={draftName} placeholder="Profile name" />
      </label>
      <label>
        <span>Qualities (comma-separated)</span>
        <input
          class="mono-input"
          bind:value={draftItems}
          placeholder="e.g. HDTV-720p, Bluray-1080p"
        />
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
        <div class="row-main">
          <strong>{profile.name}</strong>
          <div class="quality-chips">
            {#each profile.items as q (q)}
              <Badge variant="quality" size="xs">{q}</Badge>
            {:else}
              <span class="muted">No qualities assigned</span>
            {/each}
          </div>
        </div>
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
      <li class="empty">No quality profiles configured.</li>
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
  .edit-form input {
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
  .edit-form input.mono-input {
    font-family: var(--cui-font-mono);
  }
  .edit-form input:focus {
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
  .row-main {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .quality-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .muted {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .row-actions,
  .form-actions {
    display: flex;
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }
</style>
