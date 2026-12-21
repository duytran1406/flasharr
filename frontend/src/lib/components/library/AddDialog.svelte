<script lang="ts">
  import { CircleAlert, Film, ListPlus, Tv, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import LibrarySettingsFields from './LibrarySettingsFields.svelte';
  import TagPicker from './TagPicker.svelte';
  import ToggleRow from './ToggleRow.svelte';
  import {
    buildAddRequest,
    defaultProfileId,
    defaultRootFolderId,
    errorMessage,
    libraryActions,
    loadLibraryOptions,
    resolveLibraryPoster,
    resolveSeriesTvdbId,
    type LibraryKind,
  } from './libraryCrud';

  /**
   * Add a movie (by TMDB id) or a series (by TVDB id) to the library.
   * A series that only has a TMDB id gets its TVDB id looked up on open.
   */
  interface Props {
    open: boolean;
    kind: LibraryKind;
    tmdbId?: number | null;
    tvdbId?: number | null;
    title?: string;
    year?: number | string | null;
    posterPath?: string | null;
    onClose: () => void;
    /** Called with the new library id after a successful add. */
    onAdded?: (libraryId: number, monitored: boolean) => void;
  }

  let {
    open,
    kind,
    tmdbId = null,
    tvdbId = null,
    title = '',
    year = null,
    posterPath = null,
    onClose,
    onAdded,
  }: Props = $props();

  let monitored = $state(false);
  let searchOnAdd = $state(false);
  let seasonFolder = $state(true);
  let rootFolderId = $state<number | null>(null);
  let qualityProfileId = $state<number | null>(null);
  let tags = $state<string[]>([]);

  let rootFolders = $state<RootFolderDto[]>([]);
  let profiles = $state<QualityProfileDto[]>([]);
  let knownTags = $state<TagDto[]>([]);
  let optionsLoading = $state(false);
  let optionsError = $state<string | null>(null);

  let resolvedTvdbId = $state<number | null>(null);
  let resolving = $state(false);
  let resolveFailed = $state(false);
  let busy = $state(false);
  let formError = $state<string | null>(null);
  let posterFailed = $state(false);

  const noun = $derived(kind === 'movies' ? 'Movie' : 'Series');
  const poster = $derived(resolveLibraryPoster(posterPath, 'w185'));
  const missingFolder = $derived(!optionsLoading && rootFolders.length === 0);
  const canAdd = $derived(
    !busy &&
      !optionsLoading &&
      !resolving &&
      !missingFolder &&
      (kind === 'movies' ? Boolean(tmdbId) : Boolean(resolvedTvdbId)),
  );

  $effect(() => {
    if (!open) return;
    const currentKind = kind;
    const currentTmdb = tmdbId;
    const currentTvdb = tvdbId;

    monitored = false;
    searchOnAdd = false;
    seasonFolder = true;
    tags = [];
    formError = null;
    posterFailed = false;
    resolveFailed = false;
    resolvedTvdbId = currentTvdb && currentTvdb > 0 ? currentTvdb : null;

    let cancelled = false;
    optionsLoading = true;
    optionsError = null;
    void loadLibraryOptions(currentKind).then((opts) => {
      if (cancelled) return;
      rootFolders = opts.rootFolders;
      profiles = opts.profiles;
      knownTags = opts.tags;
      optionsError = opts.error;
      rootFolderId = defaultRootFolderId(opts.rootFolders);
      qualityProfileId = defaultProfileId(opts.profiles);
      optionsLoading = false;
    });

    if (currentKind === 'series' && !resolvedTvdbId && currentTmdb) {
      resolving = true;
      void resolveSeriesTvdbId(currentTmdb).then((id) => {
        if (cancelled) return;
        resolvedTvdbId = id;
        resolveFailed = id === null;
        resolving = false;
      });
    } else {
      resolving = false;
    }

    return () => {
      cancelled = true;
    };
  });

  async function handleAdd() {
    if (!canAdd) return;
    formError = null;
    let body;
    try {
      body = buildAddRequest({
        kind,
        tmdbId,
        tvdbId: resolvedTvdbId,
        rootFolderId,
        qualityProfileId,
        monitored,
        tags,
        seasonFolder,
        searchOnAdd,
      });
    } catch (err) {
      formError = errorMessage(err, 'This title cannot be added.');
      return;
    }
    busy = true;
    const id = await libraryActions.add(kind, body, title);
    busy = false;
    if (id === null) return;
    onAdded?.(id, monitored);
    onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Add {noun.toLowerCase()} to library" maxWidth="520px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><ListPlus size={20} aria-hidden="true" /></span>
      <h2 class="modal-title">Add {noun} to Library</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="add-body">
    <div class="title-card">
      {#if poster && !posterFailed}
        <img
          class="tc-poster"
          src={poster}
          alt=""
          loading="lazy"
          onerror={() => {
            posterFailed = true;
          }}
        />
      {:else}
        <span class="tc-poster tc-fallback" aria-hidden="true">
          {#if kind === 'movies'}<Film size={20} />{:else}<Tv size={20} />{/if}
        </span>
      {/if}
      <div class="tc-text">
        <p class="tc-title">{title || `Untitled ${noun.toLowerCase()}`}</p>
        <p class="tc-meta">
          {noun}{year ? ` · ${String(year).slice(0, 4)}` : ''}
          {#if kind === 'series' && resolving}
            · Looking up TVDB id…
          {:else if kind === 'series' && resolvedTvdbId}
            · TVDB {resolvedTvdbId}
          {/if}
        </p>
      </div>
    </div>

    {#if resolveFailed}
      <div class="callout danger" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>
          No TVDB id was found for this series, and series are added by TVDB id. Check the TheTVDB
          key in Settings, then try again.
        </span>
      </div>
    {/if}
    {#if optionsError}
      <div class="callout danger" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{optionsError}</span>
      </div>
    {/if}

    <LibrarySettingsFields
      bind:rootFolderId
      bind:qualityProfileId
      {rootFolders}
      {profiles}
      loading={optionsLoading}
      disabled={busy}
    />

    <div class="toggles">
      <ToggleRow
        bind:checked={monitored}
        label="Monitor this title"
        description={monitored
          ? 'Tracks missing releases and upgrades. Automatic downloads require Auto-Grab.'
          : 'Adds the title without monitoring it for new releases.'}
        disabled={busy}
      />
      {#if kind === 'series'}
        <ToggleRow
          bind:checked={seasonFolder}
          label="Season folders"
          description="Puts each season in its own folder, like Season 01."
          disabled={busy}
        />
      {/if}
      <ToggleRow
        bind:checked={searchOnAdd}
        label="Search for missing files now"
        description={kind === 'movies'
          ? 'Starts looking for a release as soon as the movie is added.'
          : 'Starts looking for missing episodes as soon as the series is added.'}
        disabled={busy}
      />
    </div>

    <TagPicker bind:tags suggestions={knownTags.map((t) => t.label)} disabled={busy} />

    {#if formError}
      <p class="form-error" role="alert">{formError}</p>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>Cancel</Button>
      <Button variant="primary" size="sm" onclick={handleAdd} disabled={!canAdd} loading={busy}>
        <ListPlus size={16} aria-hidden="true" /> Add {noun}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .add-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .title-card {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }
  .tc-poster {
    width: 48px;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    flex: none;
    background: var(--cui-surface-2);
  }
  .tc-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
    font-size: 22px;
  }
  .tc-text {
    min-width: 0;
  }
  .tc-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .tc-meta {
    margin: 2px 0 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .toggles {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }
  .callout.danger {
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 38%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }
  .callout :global(svg) {
    font-size: 18px;
    color: var(--cui-danger);
  }
  .form-error {
    margin: 0;
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }
</style>
