<script lang="ts">
  import {
    Check,
    CircleAlert,
    FolderInput,
    FolderOpen,
    Plus,
    SlidersHorizontal,
    Tags,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal, Switch, Tag } from '@media-set/core-ui';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import {
    buildEditRequest,
    describeAutoGrab,
    libraryActions,
    loadLibraryOptions,
    matchProfileId,
    matchRootFolderId,
    mergeTagLabels,
    MINIMUM_AVAILABILITY_OPTIONS,
    rootFolderLabel,
    type EditDraft,
    type LibraryRow,
    type MovieMinimumAvailability,
  } from '$lib/services/libraryCrud';
  import {
    describeQualityProfile,
    type LibraryTitleController,
    type MonitorPreset,
  } from '$lib/components/media/libraryTitleController.svelte';
  import LibrarySettingsFields from './LibrarySettingsFields.svelte';
  import TagPicker from './TagPicker.svelte';

  /**
   * Unified Edit-Library-Title modal supporting both:
   * - Row mode (`/library`): batch-save diff patch for a table/grid row
   * - Controller mode (detail pages): live Radarr/Sonarr settings backed by `LibraryTitleController`
   */
  interface Props {
    open: boolean;
    onClose: () => void;
    // Row mode props
    row?: Pick<
      LibraryRow,
      'id' | 'kind' | 'title' | 'monitored' | 'qualityProfile' | 'rootFolderPath' | 'path' | 'tags'
    > | null;
    onSaved?: () => void;
    // Controller mode props
    controller?: LibraryTitleController;
    title?: string;
    seasons?: number[];
    onRequestDelete?: () => void;
    onFilesChanged?: () => void;
  }

  let {
    open,
    onClose,
    row = null,
    onSaved,
    controller = undefined,
    title = '',
    seasons = [],
    onRequestDelete,
    onFilesChanged,
  }: Props = $props();

  const uid = $props.id();
  const isControllerMode = $derived(Boolean(controller));

  // -------------------------------------------------------------------------
  // Row mode state (`/library` batch-save dialog)
  // -------------------------------------------------------------------------
  let monitored = $state(true);
  let qualityProfileId = $state<number | null>(null);
  let rootFolderId = $state<number | null>(null);
  let tags = $state<string[]>([]);
  let moveFiles = $state(true);
  let initial = $state<EditDraft | null>(null);

  let rootFolders = $state<RootFolderDto[]>([]);
  let profiles = $state<QualityProfileDto[]>([]);
  let knownTags = $state<TagDto[]>([]);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let busy = $state(false);

  const rowNoun = $derived(row?.kind === 'movies' ? 'Movie' : 'Series');
  const draft = $derived<EditDraft>({ monitored, qualityProfileId, rootFolderId, tags, moveFiles });
  const patch = $derived(initial ? buildEditRequest(initial, draft) : null);
  const folderChanged = $derived(
    initial !== null && rootFolderId !== null && rootFolderId !== initial.rootFolderId,
  );

  $effect(() => {
    if (!open || controller || !row) return;
    const target = row;
    monitored = target.monitored;
    tags = [...target.tags];
    moveFiles = true;
    qualityProfileId = null;
    rootFolderId = null;
    initial = null;
    loading = true;
    loadError = null;

    let cancelled = false;
    void loadLibraryOptions(target.kind).then((opts) => {
      if (cancelled) return;
      rootFolders = opts.rootFolders;
      profiles = opts.profiles;
      knownTags = opts.tags;
      loadError = opts.error;
      qualityProfileId = matchProfileId(opts.profiles, target.qualityProfile);
      rootFolderId = matchRootFolderId(opts.rootFolders, target.rootFolderPath, target.path);
      initial = {
        monitored: target.monitored,
        qualityProfileId,
        rootFolderId,
        tags: [...target.tags],
        moveFiles: true,
      };
      loading = false;
    });
    return () => {
      cancelled = true;
    };
  });

  async function handleSaveRow() {
    if (!row || !patch || busy) return;
    busy = true;
    const ok = await libraryActions.edit(row.kind, row.id, patch, row.title);
    busy = false;
    if (!ok) return;
    onSaved?.();
    onClose();
  }

  // -------------------------------------------------------------------------
  // Controller mode state (detail pages)
  // -------------------------------------------------------------------------
  const profileSelectId = `${uid}-profile`;
  const availabilitySelectId = `${uid}-availability`;
  const folderSelectId = `${uid}-folder`;
  const presetSelectId = `${uid}-preset`;
  const tagInputId = `${uid}-tag-input`;

  let ctlMonitored = $state(false);
  let ctlSeasonFolder = $state(false);
  let pendingFolderId = $state<number | null>(null);
  let ctlMoveFiles = $state(true);
  let draftTags = $state<string[] | null>(null);
  let newTagText = $state('');
  let preset = $state<MonitorPreset>('all');

  let previousTitleId: number | null = null;
  $effect(() => {
    if (!controller) return;
    ctlMonitored = controller.monitored;
    ctlSeasonFolder = controller.seasonFolder;
    const activeId = controller.titleId;
    if (activeId !== previousTitleId) {
      previousTitleId = activeId;
      pendingFolderId = null;
      ctlMoveFiles = true;
      draftTags = null;
      newTagText = '';
    }
  });

  const isSeries = $derived(controller?.kind === 'series');
  const selectedProfile = $derived(
    controller?.qualityProfiles.find((p) => p.id === controller.activeProfileId) ?? null,
  );
  const currentFolder = $derived(controller?.activeRootFolder ?? null);
  const folderChoice = $derived(pendingFolderId ?? currentFolder?.id ?? null);
  const folderDirty = $derived(
    pendingFolderId !== null && pendingFolderId !== (currentFolder?.id ?? null),
  );
  const shownTags = $derived(draftTags ?? controller?.activeTags ?? []);
  const tagsDirty = $derived(
    Boolean(
      controller &&
        (newTagText.trim().length > 0 ||
          (draftTags !== null &&
            (draftTags.length !== controller.activeTags.length ||
              draftTags.some((t) => !controller.activeTags.includes(t))))),
    ),
  );
  const tagChoices = $derived.by(() => {
    if (!controller) return [];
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
    controller?.titlePath ?? controller?.rootFolderPath ?? 'Default library folder',
  );
  const selectedAvailabilityHint = $derived(
    MINIMUM_AVAILABILITY_OPTIONS.find((opt) => opt.value === controller?.minimumAvailability)
      ?.hint ?? 'Earliest release window Auto-Grab is allowed to download.',
  );

  function toggleTag(label: string) {
    if (!controller) return;
    const base = draftTags ?? [...controller.activeTags];
    const exists = base.some((t) => t.toLowerCase() === label.toLowerCase());
    draftTags = exists
      ? base.filter((t) => t.toLowerCase() !== label.toLowerCase())
      : [...base, label];
  }

  function addTypedTags() {
    if (!controller || !newTagText.trim()) return;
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
    if (!controller) return;
    await controller.toggleMonitored();
    ctlMonitored = controller.monitored;
    onFilesChanged?.();
  }

  async function handleChangeAvailability(next: MovieMinimumAvailability) {
    if (!controller) return;
    await controller.changeMinimumAvailability(next);
    onFilesChanged?.();
  }

  async function handleToggleSeasonFolder() {
    if (!controller) return;
    await controller.toggleSeasonFolder();
    ctlSeasonFolder = controller.seasonFolder;
    onFilesChanged?.();
  }

  async function handleChangeProfile(nextId: number) {
    if (!controller) return;
    await controller.changeQualityProfile(nextId);
    onFilesChanged?.();
  }

  async function handleApplyPreset() {
    if (!controller) return;
    await controller.applyMonitorPreset(preset, seasons);
    onFilesChanged?.();
  }

  async function saveTags() {
    if (!controller) return;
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
    if (!controller || pendingFolderId === null) return;
    if (await controller.changeRootFolder(pendingFolderId, ctlMoveFiles)) {
      pendingFolderId = null;
      onFilesChanged?.();
    }
  }

  const ariaLabel = $derived(
    controller
      ? `Edit ${isSeries ? 'series' : 'movie'} settings for ${title}`
      : `Edit ${rowNoun.toLowerCase()}`,
  );
</script>

<Modal {open} {onClose} size={isControllerMode ? 'lg' : 'md'} {ariaLabel}>
  {#snippet header()}
    {#if controller}
      <div class="header-lead">
        <span class="modal-icon" aria-hidden="true">
          <SlidersHorizontal size={20} aria-hidden="true" />
        </span>
        <div class="header-copy">
          <h2 class="modal-title">Edit {isSeries ? 'series' : 'movie'} settings</h2>
          <p class="modal-subtitle">{title}</p>
        </div>
      </div>
      <button
        type="button"
        class="cui-icon-button"
        aria-label="Close settings modal"
        onclick={onClose}
      >
        <X size={18} aria-hidden="true" />
      </button>
    {:else}
      <div class="header-lead">
        <span class="modal-icon" aria-hidden="true">
          <SlidersHorizontal size={20} aria-hidden="true" />
        </span>
        <h2 class="modal-title">Edit {rowNoun.toLowerCase()}</h2>
      </div>
      <button type="button" class="cui-icon-button close-btn" aria-label="Close" onclick={onClose}>
        <X size={16} aria-hidden="true" />
      </button>
    {/if}
  {/snippet}

  {#if controller}
    <div class="manage-grid" role="group" aria-label={`${title} library settings`}>
      <div class="control-block">
        <span class="control-label">Monitoring</span>
        <Switch
          bind:checked={ctlMonitored}
          label="Monitor this title"
          description={describeAutoGrab(controller.kind, controller.monitored)}
          disabled={controller.togglingMonitor}
          onChange={() => void handleToggleMonitored()}
        />
      </div>

      {#if !isSeries}
        <div class="control-block">
          <label class="control-label" for={availabilitySelectId}>Minimum availability</label>
          <select
            id={availabilitySelectId}
            aria-describedby="{uid}-availability-hint"
            class="cui-field"
            disabled={controller.savingAvailability}
            value={controller.minimumAvailability}
            onchange={(e) =>
              handleChangeAvailability(e.currentTarget.value as MovieMinimumAvailability)}
          >
            {#each MINIMUM_AVAILABILITY_OPTIONS as opt (opt.value)}
              <option value={opt.value}>{opt.label}</option>
            {/each}
          </select>
          <p class="control-hint" id="{uid}-availability-hint">{selectedAvailabilityHint}</p>
        </div>
      {:else}
        <div class="control-block">
          <span class="control-label">Directory layout</span>
          <Switch
            bind:checked={ctlSeasonFolder}
            label="Season Subfolders"
            description={controller.seasonFolder
              ? 'Organizes episodes into Season 01, Season 02 folders for Jellyfin, Emby, and Plex.'
              : 'Places all episode files directly inside the series root folder.'}
            disabled={controller.savingSeasonFolder}
            onChange={() => void handleToggleSeasonFolder()}
          />
        </div>
      {/if}

      <div class="control-block">
        <div class="label-row">
          <label class="control-label" for={profileSelectId}>Quality profile</label>
          {#if controller.hasFile}
            <Badge tone={controller.cutoffMet ? 'success' : 'warning'} size="xs">
              {controller.cutoffMet ? 'Cutoff met' : 'Upgrade wanted'}
            </Badge>
          {/if}
        </div>
        <select
          id={profileSelectId}
          aria-describedby="{uid}-profile-hint"
          class="cui-field"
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
        <p class="control-hint" id="{uid}-profile-hint">
          {describeQualityProfile(selectedProfile)}
        </p>
      </div>

      {#if isSeries && seasons.length > 0}
        <div class="control-block">
          <label class="control-label" for={presetSelectId}>Episode monitoring preset</label>
          <div class="inline-row">
            <select
              id={presetSelectId}
              class="cui-field"
              bind:value={preset}
              disabled={controller.applyingPreset}
            >
              <option value="all">All episodes</option>
              <option value="missing">Missing episodes only</option>
              <option value="latest">Latest season only</option>
              <option value="none">None (pause series)</option>
            </select>
            <Button
              variant="secondary"
              loading={controller.applyingPreset}
              disabled={controller.applyingPreset}
              onclick={handleApplyPreset}
            >
              Apply
            </Button>
          </div>
          <p class="control-hint">
            Fine-tune single seasons and episodes directly in the season list.
          </p>
        </div>
      {/if}

      <div class="control-block span-full">
        <div class="label-row">
          {#if controller.rootFolders.length > 1}
            <label class="control-label" for={folderSelectId}>Root folder and disk path</label>
          {:else}
            <span class="control-label">Root folder and disk path</span>
          {/if}
        </div>
        <code class="path-readout-code">{pathDisplay}</code>
        {#if controller.rootFolders.length > 1}
          <select
            id={folderSelectId}
            class="cui-field"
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
            <Switch
              bind:checked={ctlMoveFiles}
              label="Move existing files"
              description={ctlMoveFiles
                ? 'Moves existing files on disk to the new folder.'
                : 'Files stay where they are; only new downloads use the new folder.'}
              disabled={controller.savingFolder}
            />
            <div class="inline-row">
              <Button
                variant="primary"
                loading={controller.savingFolder}
                disabled={controller.savingFolder}
                onclick={applyFolder}
              >
                <FolderInput size={18} aria-hidden="true" />
                {ctlMoveFiles ? 'Move to Folder' : 'Change Folder'}
              </Button>
              <Button variant="ghost" onclick={() => (pendingFolderId = null)}>Cancel</Button>
            </div>
          {/if}
        {/if}
      </div>

      <div class="control-block span-full">
        <label class="control-label" for={tagInputId}>Tags</label>
        {#if tagChoices.length > 0}
          <div class="inline-row" role="group" aria-label="Assigned tags">
            {#each tagChoices as label (label)}
              {@const active = shownTags.some((t) => t.toLowerCase() === label.toLowerCase())}
              <Tag
                variant="user"
                size="sm"
                {label}
                selected={active}
                disabled={controller.savingTags}
                onClick={() => toggleTag(label)}
              />
            {/each}
          </div>
        {/if}
        <div class="inline-row">
          <input
            id={tagInputId}
            type="text"
            class="cui-field"
            placeholder="4k, anime"
            bind:value={newTagText}
            disabled={controller.savingTags}
            onkeydown={handleTagInputKeydown}
          />
          <Button
            variant="secondary"
            disabled={!newTagText.trim() || controller.savingTags}
            onclick={addTypedTags}
          >
            <Plus size={18} aria-hidden="true" /> Add
          </Button>
        </div>
        {#if tagsDirty}
          <div class="inline-row">
            <Button
              variant="primary"
              loading={controller.savingTags}
              disabled={controller.savingTags}
              onclick={saveTags}
            >
              <Tags size={18} aria-hidden="true" /> Save Tags
            </Button>
            <Button variant="ghost" onclick={discardTagDraft}>Discard</Button>
          </div>
        {/if}
      </div>
    </div>
  {:else if row}
    <div class="edit-body">
      <p class="title-display">{row.title}</p>

      {#if loadError}
        <div class="callout" role="alert">
          <CircleAlert size={16} aria-hidden="true" />
          <span>{loadError}</span>
        </div>
      {/if}

      <Switch
        bind:checked={monitored}
        label="Monitor this title"
        description={monitored
          ? 'Tracks missing releases and upgrades. Automatic downloads require Auto-Grab.'
          : 'Keeps existing files and skips automatic searches.'}
        disabled={busy}
      />

      <LibrarySettingsFields
        bind:rootFolderId
        bind:qualityProfileId
        {rootFolders}
        {profiles}
        {loading}
        disabled={busy}
      />

      {#if folderChanged}
        <Switch
          bind:checked={moveFiles}
          label="Move existing files"
          description={moveFiles
            ? 'Files on disk move to the new library folder.'
            : 'Files stay where they are; only new downloads use the new folder.'}
          disabled={busy}
        />
      {/if}

      <TagPicker bind:tags suggestions={knownTags.map((t) => t.label)} disabled={busy} />

      {#if row.path}
        <p class="path-readout" title={row.path}>
          <FolderOpen size={16} aria-hidden="true" />
          <span>{row.path}</span>
        </p>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    {#if controller}
      {#if onRequestDelete}
        <Button
          variant="ghost"
          accent="var(--cui-danger)"
          onclick={() => {
            onClose();
            onRequestDelete();
          }}
        >
          <Trash2 size={18} aria-hidden="true" /> Remove from Library…
        </Button>
      {/if}
      <Button href={resolve('/arr/settings')} variant="ghost" onclick={onClose}>
        Global Profiles &amp; Folders
      </Button>
      <Button variant="secondary" onclick={onClose}>Done</Button>
    {:else}
      <div class="modal-actions">
        <span class="change-note" aria-live="polite">
          {!loading && !patch ? 'No changes yet' : ''}
        </span>
        <Button variant="ghost" size="md" onclick={onClose} disabled={busy}>Cancel</Button>
        <Button
          variant="primary"
          size="md"
          onclick={handleSaveRow}
          disabled={busy || loading || !patch}
          loading={busy}
        >
          <Check size={16} aria-hidden="true" /> Save changes
        </Button>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .header-copy {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .modal-subtitle {
    overflow-wrap: anywhere;
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .edit-body {
    display: grid;
    gap: var(--cui-space-lg);
  }
  .title-display {
    margin: 0;
    font-size: var(--cui-text-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .change-note {
    margin-right: auto;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .callout :global(svg) {
    flex: none;
    color: var(--cui-danger);
  }
  .path-readout {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
  }
  .path-readout span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .manage-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr));
    gap: var(--cui-space-lg);
    font-size: var(--cui-text-sm);
    overflow-wrap: anywhere;
  }
  .span-full {
    grid-column: 1 / -1;
  }
  .span-full + .span-full {
    padding-block-start: var(--cui-space-md);
    border-block-start: 1px solid var(--cui-line);
  }
  .control-block {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .label-row,
  .inline-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .label-row {
    justify-content: space-between;
  }
  .inline-row .cui-field {
    flex: 1 1 10rem;
  }
  .control-label {
    font-weight: 600;
  }
  .path-readout-code,
  .control-hint {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    margin: 0;
  }
  .path-readout-code {
    font-family: var(--cui-font-mono);
  }
  .tag-chip {
    white-space: normal;
    max-width: 100%;
  }
  .tag-chip[aria-pressed='true'] {
    color: var(--cui-primary);
    background: var(--cui-surface-selected);
  }
</style>
