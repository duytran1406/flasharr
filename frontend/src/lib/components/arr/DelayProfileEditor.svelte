<script lang="ts">
  import { Hourglass, Plus, Save, Trash2, TriangleAlert, X } from 'lucide-svelte';
  /**
   * Authentic Sonarr/Radarr Delay Profiles Tile Grid + Modal Editor (`DelayProfileEditor.svelte`).
   * Renders the Default Protocol Order tile, each configured Delay Profile tile, and a
   * `+` Add Delay Profile tile. Clicking a tile opens a `<Modal>` with `Delete` on the left
   * and `Cancel` / `Save` on the right.
   */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';
  import {
    DELAY_MINUTE_PRESETS,
    DELAY_PROTOCOL_OPTIONS,
    delayMinutesToSeconds,
    delaySecondsToMinutes,
    formatDelayHoldSummary,
    formatDelayWindowLabel,
    getDelayProtocolMeta,
  } from './arrOpsHelpers';

  interface Props {
    profiles: DelayProfileDto[];
    onSave: (profile: DelayProfileDto) => Promise<void> | void;
    onRemove: (id: number) => Promise<void> | void;
  }

  let { profiles, onSave, onRemove }: Props = $props();

  let modalOpen = $state(false);
  let draftId = $state(0);
  let draftName = $state('');
  let draftMinutes = $state(30);
  let draftProtocol = $state('debrid_direct');
  let saving = $state(false);
  let deleting = $state(false);
  let confirmingDelete = $state(false);
  let errorMsg = $state('');

  const liveSummary = $derived(
    formatDelayHoldSummary(delayMinutesToSeconds(draftMinutes), draftProtocol),
  );

  function openCreate(): void {
    draftId = 0;
    draftName = '';
    draftMinutes = 30;
    draftProtocol = 'debrid_direct';
    confirmingDelete = false;
    errorMsg = '';
    modalOpen = true;
  }

  function openEdit(profile: DelayProfileDto): void {
    draftId = profile.id;
    draftName = profile.name;
    draftMinutes = delaySecondsToMinutes(profile.delay_seconds);
    draftProtocol = profile.preferred_protocol || 'debrid_direct';
    confirmingDelete = false;
    errorMsg = '';
    modalOpen = true;
  }

  function closeModal(): void {
    if (saving || deleting) return;
    modalOpen = false;
    confirmingDelete = false;
    errorMsg = '';
  }

  async function saveDelayRule(): Promise<void> {
    const cleanName = draftName.trim();
    if (!cleanName) {
      errorMsg = 'Enter a delay profile name (for example, "Wait 30m for VIP / Debrid").';
      return;
    }
    errorMsg = '';
    saving = true;
    try {
      await onSave({
        id: draftId,
        name: cleanName,
        delay_seconds: delayMinutesToSeconds(draftMinutes),
        preferred_protocol: draftProtocol,
      });
      modalOpen = false;
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : 'Could not save delay profile.';
    } finally {
      saving = false;
    }
  }

  async function handleDeleteCurrent(): Promise<void> {
    if (draftId <= 0) return;
    deleting = true;
    errorMsg = '';
    try {
      await onRemove(draftId);
      confirmingDelete = false;
      modalOpen = false;
    } catch (err) {
      confirmingDelete = false;
      errorMsg = err instanceof Error ? err.message : 'Could not remove delay profile.';
    } finally {
      deleting = false;
    }
  }
</script>

<div class="arr-tile-grid" role="group" aria-label="Delay profiles">
  <div class="arr-tile is-default">
    <div class="tile-top">
      <strong class="tile-name">Default Protocol Priority</strong>
      <Badge variant="success" size="xs" text="0 MIN · INSTANT" />
    </div>
    <div class="proto-chain-pills">
      <span class="proto-pill vip">1. Fshare VIP (+45)</span>
      <span class="proto-pill debrid">2. Debrid (+30)</span>
      <span class="proto-pill http">3. HTTP (+15)</span>
      <span class="proto-pill p2p">4. Torrent</span>
    </div>
    <p class="tile-note">Grabs highest-scored match immediately when no hold delay rule applies.</p>
  </div>

  {#each profiles as profile (profile.id)}
    {@const proto = getDelayProtocolMeta(profile.preferred_protocol)}
    <button type="button" class="arr-tile is-clickable" onclick={() => openEdit(profile)}>
      <div class="tile-top">
        <strong class="tile-name">{profile.name}</strong>
        <Badge variant={proto.badge} size="xs" text={proto.shortLabel} />
      </div>
      <div class="proto-chain-pills">
        <span class="hold-pill">{formatDelayWindowLabel(profile.delay_seconds)}</span>
        <span class="proto-pill">Bypass on Cutoff</span>
      </div>
      <p class="tile-note">
        {formatDelayHoldSummary(profile.delay_seconds, profile.preferred_protocol)}
      </p>
    </button>
  {/each}

  <button type="button" class="arr-add-tile" aria-label="Add delay profile" onclick={openCreate}>
    <span class="add-plus"><Plus size={24} aria-hidden="true" /></span>
    <strong>Add Delay Profile</strong>
    <span class="add-hint">Hold P2P torrents for VIP / Debrid</span>
  </button>
</div>

<Modal
  open={modalOpen}
  onClose={closeModal}
  maxWidth="580px"
  accent="var(--cui-primary)"
  ariaLabel={draftId === 0 ? 'Add Delay Profile' : `Edit Delay Profile - ${draftName}`}
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Hourglass size={18} aria-hidden="true" /></span>
          <h3>{draftId === 0 ? 'Add Delay Profile' : `Edit Delay Profile - ${draftName}`}</h3>
        </div>
        <p class="modal-sub">
          Hold fallback torrents briefly so Fshare VIP or Cached Debrid uploads can win first.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close delay profile editor"
        disabled={saving || deleting}
        onclick={closeModal}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    class="edit-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveDelayRule();
    }}
  >
    {#if errorMsg}
      <div class="inline-alert" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{errorMsg}</span>
      </div>
    {/if}

    <label class="field-col" for="delay-rule-name">
      <span class="field-caption">NAME</span>
      <input
        id="delay-rule-name"
        class="cyber-input"
        type="text"
        bind:value={draftName}
        placeholder="e.g. Wait 30m for Fshare VIP / Debrid"
        required
      />
    </label>

    <label class="field-col" for="delay-rule-protocol">
      <span class="field-caption">PREFERRED PROTOCOL (GRABS IMMEDIATELY)</span>
      <select id="delay-rule-protocol" class="cyber-select" bind:value={draftProtocol}>
        {#each DELAY_PROTOCOL_OPTIONS as opt (opt.value)}
          <option value={opt.value}>{opt.label}</option>
        {/each}
      </select>
    </label>

    <div class="field-col">
      <span class="field-caption">FALLBACK TORRENT DELAY (MINUTES)</span>
      <div class="preset-chips" role="group" aria-label="Quick delay duration presets">
        {#each DELAY_MINUTE_PRESETS as preset (preset.minutes)}
          <button
            type="button"
            class="preset-chip"
            class:active={draftMinutes === preset.minutes}
            onclick={() => (draftMinutes = preset.minutes)}
          >
            {preset.label}
          </button>
        {/each}
      </div>

      <label class="minutes-row" for="delay-rule-minutes">
        <span>Custom minutes:</span>
        <input
          id="delay-rule-minutes"
          class="cyber-input mono-input"
          type="number"
          min="0"
          max="10080"
          step="5"
          bind:value={draftMinutes}
        />
      </label>
    </div>

    <p class="live-preview">{liveSummary}</p>
  </form>

  {#snippet footer()}
    <div class="arr-modal-footer">
      <div class="footer-left">
        {#if draftId > 0}
          {#if confirmingDelete}
            <Button
              variant="danger"
              size="sm"
              loading={deleting}
              disabled={saving}
              onclick={() => void handleDeleteCurrent()}
              ><Trash2 size={16} aria-hidden="true" />
              Confirm Delete
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={saving || deleting}
              onclick={() => (confirmingDelete = false)}
            >
              Keep
            </Button>
          {:else}
            <Button
              variant="danger"
              size="sm"
              disabled={saving || deleting}
              onclick={() => (confirmingDelete = true)}
              ><Trash2 size={16} aria-hidden="true" />
              Delete
            </Button>
          {/if}
        {/if}
      </div>
      <div class="footer-right">
        <Button variant="ghost" size="sm" disabled={saving || deleting} onclick={closeModal}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          loading={saving}
          disabled={deleting}
          onclick={() => void saveDelayRule()}
          ><Save size={16} aria-hidden="true" />
          Save
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .arr-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 265px), 1fr));
    gap: var(--cui-space-sm);
  }

  .arr-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.5rem;
    min-height: 126px;
    padding: 0.85rem 1rem;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    color: inherit;
    text-align: start;
    min-width: 0;
  }

  .arr-tile.is-default {
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .arr-tile.is-clickable {
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-tile.is-clickable:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
  }

  .tile-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .tile-name {
    font-family: var(--cui-font-heading);
    font-size: 0.92rem;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .proto-chain-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .proto-pill,
  .hold-pill {
    padding: 2px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.63rem;
    color: var(--cui-text-secondary);
  }

  .proto-pill.vip {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 32%, var(--cui-glass-border));
  }

  .proto-pill.debrid {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
  }

  .hold-pill {
    color: var(--cui-primary);
    font-weight: 700;
  }

  .tile-note {
    margin: 0;
    font-size: 0.72rem;
    line-height: 1.38;
    color: var(--cui-text-tertiary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 126px;
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-md);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-add-tile:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .add-plus {
    font-size: 1.6rem;
    color: var(--cui-primary);
  }

  .arr-add-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .add-hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .edit-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .inline-alert {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .inline-alert :global(svg) {
    color: var(--cui-danger);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .cyber-input,
  .cyber-select {
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .mono-input {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    max-width: 7.5rem;
  }

  .preset-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .preset-chip {
    min-height: 32px;
    padding: 0 10px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    cursor: pointer;
  }

  .preset-chip.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .minutes-row {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    margin-top: 4px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .live-preview {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, transparent);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-primary);
  }

  .arr-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    width: 100%;
  }

  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .arr-tile.is-clickable,
    .arr-add-tile {
      transition: none;
    }
  }
</style>
