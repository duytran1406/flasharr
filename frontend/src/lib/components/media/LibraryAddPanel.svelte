<script lang="ts">
  import { ListPlus, Plus } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Button } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import { resolveTvRoute } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import {
    buildAddTitleRequest,
    describeAutoGrab,
    loadLibraryOptions,
    mergeTagLabels,
    rootFolderLabel,
    titleNoun,
    type LibraryTitleKind,
  } from './libraryCrud';
  import { describeQualityProfile } from './libraryTitleController.svelte';

  interface Props {
    kind: LibraryTitleKind;
    title: string;
    tmdbId?: number | null;
    tvdbId?: number | null;
    /** Compact panels start collapsed behind one button. */
    compact?: boolean;
    /** Hide inline heading when hosted inside TitleAddModal. */
    inModal?: boolean;
    disabled?: boolean;
    onCancel?: () => void;
    /** Called with the new library id (or `null` when it already existed). */
    onAdded: (libraryId: number | null) => void | Promise<void>;
  }

  let {
    kind,
    title,
    tmdbId = null,
    tvdbId = null,
    compact = false,
    inModal = false,
    disabled = false,
    onCancel,
    onAdded,
  }: Props = $props();

  const uid = $props.id();
  const folderId = `${uid}-folder`;
  const profileId = `${uid}-profile`;
  const searchId = `${uid}-search`;
  const seasonFolderId = `${uid}-season-folder`;
  const monitorId = `${uid}-monitor`;
  const tagInputId = `${uid}-tag-input`;

  // svelte-ignore state_referenced_locally
  let expanded = $state(!compact || inModal);
  let optionsLoading = $state(true);
  let rootFolders = $state<RootFolderDto[]>([]);
  let qualityProfiles = $state<QualityProfileDto[]>([]);
  let tags = $state<TagDto[]>([]);

  let selectedFolderId = $state<number | null>(null);
  let selectedProfileId = $state<number | null>(null);
  let selectedTags = $state<string[]>([]);
  let newTagText = $state('');
  let monitored = $state(false);
  let seasonFolder = $state(true);
  let searchOnAdd = $state(false);
  let submitting = $state(false);
  let errorMessage = $state<string | null>(null);

  const noun = $derived(titleNoun(kind));
  const selectedProfile = $derived(qualityProfiles.find((p) => p.id === selectedProfileId) ?? null);

  onMount(() => {
    void loadLibraryOptions(kind).then((opts) => {
      rootFolders = opts.rootFolders;
      qualityProfiles = opts.qualityProfiles;
      tags = opts.tags;
      selectedFolderId = opts.rootFolders[0]?.id ?? null;
      selectedProfileId = opts.qualityProfiles[0]?.id ?? null;
      optionsLoading = false;
    });
  });

  const availableTagLabels = $derived.by(() => {
    const list: string[] = [];
    const pushUnique = (raw: string) => {
      const clean = raw.trim();
      if (clean && !list.some((item) => item.toLowerCase() === clean.toLowerCase())) {
        list.push(clean);
      }
    };
    for (const t of tags) pushUnique(t.label);
    for (const t of selectedTags) pushUnique(t);
    return list;
  });

  function toggleTag(label: string) {
    const exists = selectedTags.some((t) => t.toLowerCase() === label.toLowerCase());
    selectedTags = exists
      ? selectedTags.filter((t) => t.toLowerCase() !== label.toLowerCase())
      : [...selectedTags, label];
  }

  function addTypedTags() {
    if (!newTagText.trim()) return;
    selectedTags = mergeTagLabels(selectedTags, newTagText);
    newTagText = '';
  }

  function handleTagKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' || event.key === ',') {
      event.preventDefault();
      addTypedTags();
    }
  }

  async function resolveTvdb(): Promise<number | null> {
    if (tvdbId && tvdbId > 0) return tvdbId;
    if (!tmdbId || tmdbId <= 0) return null;
    const detail = await api
      .get<{ tvdb_id?: number | null }>(`/api/discovery/series/${tmdbId}`)
      .catch(() => null);
    if (detail?.tvdb_id && detail.tvdb_id > 0) return detail.tvdb_id;
    const route = await resolveTvRoute(tmdbId);
    if (
      route &&
      route.canonical_tvdb_id > 0 &&
      (route.legacy_tmdb_id === tmdbId || route.legacy_tmdb_id === 0)
    ) {
      return route.canonical_tvdb_id;
    }
    return null;
  }

  async function submit() {
    if (submitting) return;
    submitting = true;
    errorMessage = null;
    try {
      const resolvedTvdb = kind === 'series' ? await resolveTvdb() : null;
      const finalTags = newTagText.trim() ? mergeTagLabels(selectedTags, newTagText) : selectedTags;
      const body = buildAddTitleRequest(kind, {
        tmdbId,
        tvdbId: resolvedTvdb,
        rootFolderId: selectedFolderId,
        qualityProfileId: selectedProfileId,
        monitored,
        tags: finalTags,
        seasonFolder,
        searchOnAdd,
      });
      const ticket = await api.post<CommandTicketDto>(`/api/library/${kind}`, body);
      toasts.success(
        searchOnAdd && monitored
          ? `"${title}" added. Release search requested.`
          : `"${title}" added to your library`,
      );
      const newId = Number(ticket?.id);
      await onAdded(Number.isFinite(newId) && newId > 0 ? newId : null);
    } catch (err) {
      if (err instanceof ApiError && err.code === 'conflict') {
        toasts.info(`"${title}" is already in your library`);
        await onAdded(null);
      } else {
        errorMessage = `Unable to add "${title}": ${err instanceof Error ? err.message : 'request failed'}. Check Library Folders in Profiles & Folders, then try again.`;
      }
    } finally {
      submitting = false;
    }
  }
</script>

<div class="add-panel" class:compact class:in-modal={inModal}>
  {#if !expanded}
    <Button size="md" width="100%" {disabled} onclick={() => (expanded = true)}
      ><ListPlus size={16} aria-hidden="true" /> Add to Library…</Button
    >
    <p class="hint">Choose a folder and a quality profile. Monitoring is optional.</p>
  {:else}
    {#if !inModal}
      <div class="add-head">
        <ListPlus size={16} aria-hidden="true" />
        <span class="add-title">Add {noun} to Library</span>
      </div>
    {/if}

    <div class="field">
      <label class="field-label" for={folderId}>Library Folder</label>
      <select
        id={folderId}
        class="field-select"
        bind:value={selectedFolderId}
        disabled={optionsLoading || submitting || rootFolders.length === 0}
      >
        {#if optionsLoading}
          <option value={null}>Loading folders…</option>
        {:else if rootFolders.length === 0}
          <option value={null}>Default folder</option>
        {:else}
          {#each rootFolders as folder (folder.id)}
            <option value={folder.id}>{rootFolderLabel(folder)}</option>
          {/each}
        {/if}
      </select>
      {#if !optionsLoading && rootFolders.length === 0}
        <p class="field-hint">
          No library folders yet.
          <a href={resolve('/arr/settings')}>Add one in Profiles &amp; Folders</a>.
        </p>
      {/if}
    </div>

    <div class="field">
      <label class="field-label" for={profileId}>Quality Profile</label>
      <select
        id={profileId}
        class="field-select"
        bind:value={selectedProfileId}
        disabled={optionsLoading || submitting || qualityProfiles.length === 0}
      >
        {#if qualityProfiles.length === 0}
          <option value={null}>{optionsLoading ? 'Loading profiles…' : 'Default profile'}</option>
        {:else}
          {#each qualityProfiles as profile (profile.id)}
            <option value={profile.id}>{profile.name}</option>
          {/each}
        {/if}
      </select>
      <p class="field-hint">{describeQualityProfile(selectedProfile)}</p>
    </div>

    <div class="field tag-field">
      <label class="field-label" for={tagInputId}>Tags (optional)</label>
      {#if availableTagLabels.length > 0}
        <div class="tag-chips" role="group" aria-label="Selected tags">
          {#each availableTagLabels as label (label)}
            {@const active = selectedTags.some((t) => t.toLowerCase() === label.toLowerCase())}
            <button
              type="button"
              class="tag-chip"
              class:is-on={active}
              aria-pressed={active}
              disabled={submitting}
              onclick={() => toggleTag(label)}>{label}</button
            >
          {/each}
        </div>
      {/if}
      <div class="tag-add-row">
        <input
          id={tagInputId}
          type="text"
          class="tag-input"
          placeholder="Add tag (e.g. 4k, anime)"
          bind:value={newTagText}
          disabled={submitting}
          onkeydown={handleTagKeydown}
        />
        <Button
          size="sm"
          variant="secondary"
          disabled={!newTagText.trim() || submitting}
          onclick={addTypedTags}><Plus size={16} aria-hidden="true" /> Add</Button
        >
      </div>
    </div>

    <div class="checks-stack">
      <label class="check" for={monitorId}>
        <input id={monitorId} type="checkbox" bind:checked={monitored} disabled={submitting} />
        <span>
          <span class="check-title">Monitor this title</span>
          <span class="check-hint">{describeAutoGrab(kind, monitored)}</span>
        </span>
      </label>

      {#if kind === 'series'}
        <label class="check" for={seasonFolderId}>
          <input
            id={seasonFolderId}
            type="checkbox"
            bind:checked={seasonFolder}
            disabled={submitting}
          />
          <span>
            <span class="check-title">Use season folders</span>
            <span class="check-hint"
              >Stores episodes as Series/Season 01/… for Plex, Jellyfin and Emby.</span
            >
          </span>
        </label>
      {/if}

      <label class="check" for={searchId}>
        <input
          id={searchId}
          type="checkbox"
          bind:checked={searchOnAdd}
          disabled={submitting || !monitored}
        />
        <span>
          <span class="check-title">Search on add</span>
          <span class="check-hint">
            {kind === 'series'
              ? 'Request a search for missing aired episodes when added.'
              : 'Request a search for this movie when added.'}
          </span>
        </span>
      </label>
    </div>

    {#if errorMessage}
      <p class="error" role="alert">{errorMessage}</p>
    {/if}

    <div class="submit-row" class:in-modal={inModal}>
      {#if inModal && onCancel}
        <Button variant="ghost" size="sm" disabled={submitting} onclick={onCancel}>Cancel</Button>
      {:else if compact}
        <Button variant="ghost" size="sm" disabled={submitting} onclick={() => (expanded = false)}
          >Cancel</Button
        >
      {/if}
      <Button
        size={inModal ? 'sm' : 'md'}
        width={inModal ? undefined : '100%'}
        loading={submitting}
        disabled={disabled || submitting || optionsLoading}
        onclick={submit}
        ><ListPlus size={16} aria-hidden="true" />
        {submitting ? `Adding ${noun}…` : `Add ${noun} to Library`}</Button
      >
    </div>
  {/if}
</div>

<style>
  .add-panel {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }
  .hint {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }
  .add-head {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  .add-head :global(svg) {
    font-size: 1.05rem;
    color: var(--cui-primary);
  }
  .add-title {
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .field-label {
    padding: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }
  .field-select {
    min-height: var(--cui-touch-min);
    width: 100%;
    padding: 0.45rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    cursor: pointer;
  }
  .field-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .field-hint {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.38;
    color: var(--cui-text-secondary);
  }
  .field-hint a {
    color: var(--cui-primary);
  }
  .tag-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .tag-chip {
    min-height: 36px;
    overflow-wrap: anywhere;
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
  .tag-add-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  .tag-input {
    flex: 1;
    min-width: 0;
    min-height: var(--cui-touch-min);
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
  .checks-stack {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding-block: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
  }
  .check {
    min-height: var(--cui-touch-min);
    display: flex;
    align-items: flex-start;
    gap: 0.55rem;
    cursor: pointer;
  }
  .check input {
    margin-top: 2px;
    width: 17px;
    height: 17px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }
  .check input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .check > span {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .check-title {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .check-hint {
    font-size: var(--cui-text-xs);
    line-height: 1.38;
    color: var(--cui-text-secondary);
  }
  .error {
    margin: 0;
    padding: 0.55rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-2));
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }
  .submit-row {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .submit-row.in-modal {
    flex-wrap: wrap;
    flex-direction: row;
    justify-content: flex-end;
    align-items: center;
    padding-top: 0.4rem;
    border-top: 1px solid var(--cui-glass-border);
  }
  @media (max-width: 24rem) {
    .submit-row.in-modal {
      flex-direction: column;
      align-items: stretch;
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
