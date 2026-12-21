<script lang="ts">
  import { FolderInput, Plus, Tags } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Button } from '@media-set/core-ui';
  import {
    describeAutoGrab,
    mergeTagLabels,
    MINIMUM_AVAILABILITY_OPTIONS,
    rootFolderLabel,
    type MovieMinimumAvailability,
  } from './libraryCrud';
  import {
    describeQualityProfile,
    type LibraryTitleController,
    type MonitorPreset,
  } from './libraryTitleController.svelte';

  interface Props {
    controller: LibraryTitleController;
    title: string;
    /** Regular season numbers, enables Sonarr-style monitoring presets. */
    seasons?: number[];
    /** Stack or 2-column grid layout inside TitleEditModal. */
    layout?: 'stack' | 'grid';
    onFilesChanged?: () => void;
  }

  let { controller, title, seasons = [], layout = 'grid', onFilesChanged }: Props = $props();

  const uid = $props.id();
  const profileSelectId = `${uid}-profile`;
  const availabilitySelectId = `${uid}-availability`;
  const folderSelectId = `${uid}-folder`;
  const moveFilesId = `${uid}-move`;
  const presetSelectId = `${uid}-preset`;
  const tagInputId = `${uid}-tag-input`;

  let pendingFolderId = $state<number | null>(null);
  let moveFiles = $state(true);
  let draftTags = $state<string[] | null>(null);
  let newTagText = $state('');
  let preset = $state<MonitorPreset>('all');

  let previousTitleId: number | null = null;
  $effect(() => {
    const activeId = controller.titleId;
    if (activeId !== previousTitleId) {
      previousTitleId = activeId;
      pendingFolderId = null;
      moveFiles = true;
      draftTags = null;
      newTagText = '';
    }
  });

  const isSeries = $derived(controller.kind === 'series');
  const selectedProfile = $derived(
    controller.qualityProfiles.find((p) => p.id === controller.activeProfileId) ?? null,
  );
  const currentFolder = $derived(controller.activeRootFolder);
  const folderChoice = $derived(pendingFolderId ?? currentFolder?.id ?? null);
  const folderDirty = $derived(
    pendingFolderId !== null && pendingFolderId !== (currentFolder?.id ?? null),
  );
  const shownTags = $derived(draftTags ?? controller.activeTags);
  const tagsDirty = $derived(
    newTagText.trim().length > 0 ||
      (draftTags !== null &&
        (draftTags.length !== controller.activeTags.length ||
          draftTags.some((t) => !controller.activeTags.includes(t)))),
  );
  const tagChoices = $derived.by(() => {
    const labels: string[] = [];
    const pushUnique = (raw: string) => {
      const clean = raw.trim();
      if (clean && !labels.some((item) => item.toLowerCase() === clean.toLowerCase())) {
        labels.push(clean);
      }
    };
    for (const t of controller.allTags) pushUnique(t.label);
    for (const t of controller.activeTags) pushUnique(t);
    for (const t of shownTags) pushUnique(t);
    return labels;
  });
  const pathDisplay = $derived(
    controller.titlePath ?? controller.rootFolderPath ?? 'Default library folder',
  );
  const selectedAvailabilityHint = $derived(
    MINIMUM_AVAILABILITY_OPTIONS.find((opt) => opt.value === controller.minimumAvailability)
      ?.hint ?? 'Earliest release window Auto-Grab is allowed to download.',
  );

  function toggleTag(label: string) {
    const base = draftTags ?? [...controller.activeTags];
    const exists = base.some((t) => t.toLowerCase() === label.toLowerCase());
    draftTags = exists
      ? base.filter((t) => t.toLowerCase() !== label.toLowerCase())
      : [...base, label];
  }

  function addTypedTags() {
    if (!newTagText.trim()) return;
    const base = draftTags ?? [...controller.activeTags];
    draftTags = mergeTagLabels(base, newTagText);
    newTagText = '';
  }

  function handleTagInputKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' || event.key === ',') {
      event.preventDefault();
      addTypedTags();
    }
  }

  async function handleToggleMonitored() {
    await controller.toggleMonitored();
    onFilesChanged?.();
  }

  async function handleChangeAvailability(next: MovieMinimumAvailability) {
    await controller.changeMinimumAvailability(next);
    onFilesChanged?.();
  }

  async function handleToggleSeasonFolder() {
    await controller.toggleSeasonFolder();
    onFilesChanged?.();
  }

  async function handleChangeProfile(nextId: number) {
    await controller.changeQualityProfile(nextId);
    onFilesChanged?.();
  }

  async function handleApplyPreset() {
    await controller.applyMonitorPreset(preset, seasons);
    onFilesChanged?.();
  }

  async function saveTags() {
    const base = draftTags ?? [...controller.activeTags];
    const finalTags = newTagText.trim() ? mergeTagLabels(base, newTagText) : base;
    if (await controller.saveTags(finalTags)) {
      draftTags = null;
      newTagText = '';
      onFilesChanged?.();
    }
  }

  function discardTagDraft() {
    draftTags = null;
    newTagText = '';
  }

  async function applyFolder() {
    if (pendingFolderId === null) return;
    if (await controller.changeRootFolder(pendingFolderId, moveFiles)) {
      pendingFolderId = null;
      onFilesChanged?.();
    }
  }
</script>

<div
  class="manage-panel"
  class:is-grid={layout === 'grid'}
  aria-label={`${title} library settings`}
>
  <div class="control-block">
    <span class="control-label">Monitoring</span>
    <button
      type="button"
      role="switch"
      aria-checked={controller.monitored}
      class="monitor-switch"
      class:is-on={controller.monitored}
      disabled={controller.togglingMonitor}
      onclick={handleToggleMonitored}
    >
      <span class="switch-copy">
        <span class="switch-title">Monitor this title</span>
        <span class="switch-state">{controller.monitored ? 'On' : 'Paused'}</span>
      </span>
      <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
    </button>
    <p class="control-hint">{describeAutoGrab(controller.kind, controller.monitored)}</p>
  </div>

  {#if !isSeries}
    <div class="control-block">
      <label class="control-label" for={availabilitySelectId}>Minimum Availability</label>
      <select
        id={availabilitySelectId}
        class="field-select"
        disabled={controller.savingAvailability}
        value={controller.minimumAvailability}
        onchange={(e) =>
          handleChangeAvailability(e.currentTarget.value as MovieMinimumAvailability)}
      >
        {#each MINIMUM_AVAILABILITY_OPTIONS as opt (opt.value)}
          <option value={opt.value}>{opt.label}</option>
        {/each}
      </select>
      <p class="control-hint">{selectedAvailabilityHint}</p>
    </div>
  {:else}
    <div class="control-block">
      <span class="control-label">Directory Layout</span>
      <button
        type="button"
        role="switch"
        aria-checked={controller.seasonFolder}
        class="monitor-switch"
        class:is-on={controller.seasonFolder}
        disabled={controller.savingSeasonFolder}
        onclick={handleToggleSeasonFolder}
      >
        <span class="switch-copy">
          <span class="switch-title">Season Subfolders</span>
          <span class="switch-state">{controller.seasonFolder ? 'Enabled' : 'Flat'}</span>
        </span>
        <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
      </button>
      <p class="control-hint">
        {controller.seasonFolder
          ? 'Organizes episodes into Season 01, Season 02 folders for Jellyfin, Emby, and Plex.'
          : 'Places all episode files directly inside the series root folder.'}
      </p>
    </div>
  {/if}

  <div class="control-block">
    <div class="label-row">
      <label class="control-label" for={profileSelectId}>Quality Profile</label>
      {#if controller.hasFile}
        <span class="cutoff-pill" class:is-met={controller.cutoffMet}>
          {controller.cutoffMet ? 'Cutoff Met' : 'Upgrade Wanted'}
        </span>
      {/if}
    </div>
    <select
      id={profileSelectId}
      class="field-select"
      disabled={controller.savingProfile || controller.qualityProfiles.length === 0}
      value={controller.activeProfileId ?? ''}
      onchange={(e) => handleChangeProfile(Number(e.currentTarget.value))}
    >
      {#if controller.qualityProfiles.length === 0}
        <option value={controller.activeProfileId ?? ''}>
          {controller.activeProfileName || 'Default profile'}
        </option>
      {:else}
        {#each controller.qualityProfiles as profile (profile.id)}
          <option value={profile.id}>{profile.name}</option>
        {/each}
      {/if}
    </select>
    <p class="control-hint">{describeQualityProfile(selectedProfile)}</p>
  </div>

  {#if isSeries && seasons.length > 0}
    <div class="control-block">
      <label class="control-label" for={presetSelectId}>Episode Monitoring Preset</label>
      <div class="inline-row">
        <select
          id={presetSelectId}
          class="field-select"
          bind:value={preset}
          disabled={controller.applyingPreset}
        >
          <option value="all">All episodes</option>
          <option value="missing">Missing episodes only</option>
          <option value="latest">Latest season only</option>
          <option value="none">None (pause series)</option>
        </select>
        <Button
          size="sm"
          variant="secondary"
          loading={controller.applyingPreset}
          disabled={controller.applyingPreset}
          onclick={handleApplyPreset}>Apply</Button
        >
      </div>
      <p class="control-hint">Fine-tune single seasons and episodes directly in the season list.</p>
    </div>
  {/if}

  <div class="control-block span-full">
    <div class="label-row">
      <label class="control-label" for={folderSelectId}>Root Folder &amp; Disk Path</label>
      <a href={resolve('/arr/settings')} class="inline-link">Profiles &amp; Folders →</a>
    </div>
    <span class="path-readout" title={pathDisplay}>{pathDisplay}</span>
    {#if controller.rootFolders.length > 1}
      <select
        id={folderSelectId}
        class="field-select"
        value={folderChoice ?? ''}
        disabled={controller.savingFolder}
        onchange={(e) => (pendingFolderId = Number(e.currentTarget.value) || null)}
      >
        {#if currentFolder === null}
          <option value="">Choose a library folder…</option>
        {/if}
        {#each controller.rootFolders as folder (folder.id)}
          <option value={folder.id}>{rootFolderLabel(folder)}</option>
        {/each}
      </select>
      {#if folderDirty}
        <label class="check" for={moveFilesId}>
          <input id={moveFilesId} type="checkbox" bind:checked={moveFiles} />
          <span class="check-copy">Move existing files on disk to the new folder</span>
        </label>
        <div class="inline-row">
          <Button
            size="sm"
            variant="primary"
            loading={controller.savingFolder}
            disabled={controller.savingFolder}
            onclick={applyFolder}
            ><FolderInput size={16} aria-hidden="true" />
            {moveFiles ? 'Move to Folder' : 'Change Folder'}</Button
          >
          <Button size="sm" variant="ghost" onclick={() => (pendingFolderId = null)}>Cancel</Button>
        </div>
      {/if}
    {/if}
  </div>

  <div class="control-block tag-field span-full">
    <label class="control-label" for={tagInputId}>Tags</label>
    {#if tagChoices.length > 0}
      <div class="tag-chips" role="group" aria-label="Assigned tags">
        {#each tagChoices as label (label)}
          {@const active = shownTags.some((t) => t.toLowerCase() === label.toLowerCase())}
          <button
            type="button"
            class="tag-chip"
            class:is-on={active}
            aria-pressed={active}
            disabled={controller.savingTags}
            onclick={() => toggleTag(label)}>{label}</button
          >
        {/each}
      </div>
    {/if}
    <div class="inline-row">
      <input
        id={tagInputId}
        type="text"
        class="tag-input"
        placeholder="Add tag (e.g. 4k, anime)"
        bind:value={newTagText}
        disabled={controller.savingTags}
        onkeydown={handleTagInputKeydown}
      />
      <Button
        size="sm"
        variant="secondary"
        disabled={!newTagText.trim() || controller.savingTags}
        onclick={addTypedTags}><Plus size={16} aria-hidden="true" /> Add</Button
      >
    </div>
    {#if tagsDirty}
      <div class="inline-row">
        <Button
          size="sm"
          variant="primary"
          loading={controller.savingTags}
          disabled={controller.savingTags}
          onclick={saveTags}><Tags size={16} aria-hidden="true" /> Save Tags</Button
        >
        <Button size="sm" variant="ghost" onclick={discardTagDraft}>Discard</Button>
      </div>
    {/if}
  </div>
</div>

<style>
  .manage-panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .manage-panel.is-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(250px, 100%), 1fr));
    gap: 1.15rem 1.25rem;
    align-items: start;
  }
  .manage-panel.is-grid .span-full {
    grid-column: 1 / -1;
  }
  .cutoff-pill {
    padding: 1px 7px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .cutoff-pill.is-met {
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 14%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }
  .control-block {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .control-label {
    padding: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }
  .label-row,
  .inline-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .inline-row {
    justify-content: flex-start;
  }
  .inline-row .field-select {
    flex: 1;
    min-width: 0;
  }
  .control-hint {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }
  .inline-link {
    display: inline-flex;
    align-items: center;
    min-height: 24px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }
  @media (hover: hover) {
    .inline-link:hover {
      text-decoration: underline;
    }
  }
  .inline-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .field-select {
    min-height: 40px;
    width: 100%;
    padding: 0.45rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    font-weight: 600;
    cursor: pointer;
  }
  @media (hover: hover) {
    .field-select:hover:not(:disabled) {
      border-color: var(--cui-primary);
    }
  }
  .field-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .path-readout {
    padding: 0.45rem 0.7rem;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .monitor-switch {
    min-height: var(--cui-touch-min, 44px);
    width: 100%;
    padding: 0.5rem 0.75rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .monitor-switch.is-on {
    border-color: color-mix(in srgb, var(--cui-secondary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-input-bg));
  }
  .monitor-switch:disabled {
    opacity: 0.65;
    cursor: wait;
  }
  @media (hover: hover) {
    .monitor-switch:hover:not(:disabled) {
      border-color: var(--cui-primary);
    }
  }
  .monitor-switch:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .switch-copy {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
    min-width: 0;
  }
  .switch-title {
    font-size: 0.78rem;
    font-weight: 700;
  }
  .switch-state {
    padding: 1px 7px;
    border-radius: var(--cui-radius-full);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-tertiary);
  }
  .monitor-switch.is-on .switch-state {
    background: color-mix(in srgb, var(--cui-secondary) 16%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 44%, transparent);
    color: var(--cui-secondary);
  }
  .switch-track {
    width: 36px;
    height: 20px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-3);
    border: 1px solid var(--cui-glass-border);
    position: relative;
    flex-shrink: 0;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .monitor-switch.is-on .switch-track {
    background: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-secondary) 55%, var(--cui-glass-border));
  }
  .switch-thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--cui-text-secondary);
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .monitor-switch.is-on .switch-thumb {
    transform: translateX(16px);
    background: var(--cui-secondary);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    cursor: pointer;
  }
  .check input {
    width: 16px;
    height: 16px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }
  .check input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .check-copy {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .tag-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .tag-chip {
    min-height: 30px;
    padding: 0.2rem 0.65rem;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }
  .tag-chip.is-on {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .tag-chip:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .tag-input {
    flex: 1;
    min-width: 0;
    min-height: 38px;
    padding: 0.35rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .tag-input:focus-visible {
    border-color: var(--cui-primary);
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .monitor-switch,
    .switch-track,
    .switch-thumb {
      transition: none;
    }
  }
  @media (max-width: 48rem), (pointer: coarse) {
    .tag-input,
    .field-select {
      font-size: var(--cui-text-base);
    }
    .tag-chip {
      min-height: var(--cui-touch-min);
    }
  }
</style>
