<script lang="ts">
  import {
    Activity,
    Check,
    CircleCheck,
    FolderHeart,
    Hourglass,
    Pencil,
    Plus,
    Save,
    Tag,
    Trash2,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  /**
   * Auxiliary Embedded *arr panels for `/arr/settings`:
   * Delay Profiles, Reusable Library Tags, TMDB Movie Collections, and Engine Health & Diagnostics.
   */
  import { Badge, Button, Tooltip } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { CollectionDto } from '$lib/api/generated/CollectionDto';
  import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';
  import type { HealthItemDto } from '$lib/api/generated/HealthItemDto';
  import type { InstanceStatusDto } from '$lib/api/generated/InstanceStatusDto';
  import type { SaveTagRequest } from '$lib/api/generated/SaveTagRequest';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import { toasts } from '$lib/stores/toasts';
  import type { MediaScope } from './QualityProfileEditor.svelte';

  interface Props {
    mediaScope: MediaScope;
    libraryParam: 'radarr' | 'sonarr';
    delayProfiles: DelayProfileDto[];
    tags: TagDto[];
    collections: CollectionDto[];
    health: HealthItemDto[];
    engineStatus: InstanceStatusDto[];
  }

  let {
    mediaScope,
    libraryParam,
    delayProfiles = $bindable([]),
    tags = $bindable([]),
    collections = $bindable([]),
    health,
    engineStatus,
  }: Props = $props();

  const PROTOCOL_OPTIONS: readonly {
    value: string;
    label: string;
    shortLabel: string;
    badge: BadgeVariant;
  }[] = [
    {
      value: 'debrid_direct',
      label: 'Fshare VIP & Cached Debrid (Instant HTTP)',
      shortLabel: 'FSHARE VIP / DEBRID',
      badge: 'vip',
    },
    {
      value: 'direct_http',
      label: 'Direct HTTP / DDL Stream',
      shortLabel: 'DIRECT HTTP / DDL',
      badge: 'primary',
    },
    {
      value: 'torrent',
      label: 'Native BitTorrent (librqbit)',
      shortLabel: 'BITTORRENT P2P',
      badge: 'purple',
    },
    {
      value: 'usenet',
      label: 'Legacy Usenet Compatibility',
      shortLabel: 'USENET',
      badge: 'grey',
    },
  ];

  let delayEditorOpen = $state(false);
  let delayDraft = $state<DelayProfileDto>({
    id: 0,
    name: '',
    delay_seconds: 0,
    preferred_protocol: 'debrid_direct',
  });
  let savingDelay = $state(false);
  let deletingDelayId = $state<number | null>(null);
  let delayError = $state('');

  let newTagLabel = $state('');
  let editingTagId = $state<number | null>(null);
  let editingTagLabel = $state('');
  let savingTag = $state(false);
  let deletingTagId = $state<number | null>(null);
  let tagError = $state('');

  let editingCollectionId = $state<number | null>(null);
  let draftCollectionTitle = $state('');
  let draftCollectionTmdb = $state('');
  let draftCollectionMovies = $state('');
  let savingCollection = $state(false);
  let collectionError = $state('');

  $effect(() => {
    void mediaScope;
    editingCollectionId = null;
  });

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function formatDelayWindow(seconds: number): string {
    if (seconds <= 0) return '0s · Instant Grab';
    if (seconds < 60) return `${seconds}s hold`;
    if (seconds < 3600) {
      const mins = Math.floor(seconds / 60);
      const rem = seconds % 60;
      return rem > 0 ? `${mins}m ${rem}s hold` : `${mins}m hold`;
    }
    const hrs = Math.floor(seconds / 3600);
    const mins = Math.floor((seconds % 3600) / 60);
    return mins > 0 ? `${hrs}h ${mins}m hold` : `${hrs}h hold`;
  }

  function protocolMeta(proto: string): { label: string; badge: BadgeVariant } {
    const found = PROTOCOL_OPTIONS.find((p) => p.value.toLowerCase() === proto.toLowerCase());
    return found
      ? { label: found.shortLabel, badge: found.badge }
      : { label: proto, badge: 'default' };
  }

  function openNewDelayProfile(): void {
    delayDraft = { id: 0, name: '', delay_seconds: 0, preferred_protocol: 'debrid_direct' };
    delayError = '';
    delayEditorOpen = true;
  }

  function openEditDelayProfile(profile: DelayProfileDto): void {
    delayDraft = { ...profile };
    delayError = '';
    delayEditorOpen = true;
  }

  async function handleSaveDelayProfile(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    delayError = '';
    const cleanName = delayDraft.name.trim();
    if (!cleanName) {
      delayError = 'Delay profile name is required.';
      return;
    }
    const cleanSeconds = Math.max(0, Math.floor(Number(delayDraft.delay_seconds) || 0));
    savingDelay = true;
    try {
      const payload: DelayProfileDto = {
        id: delayDraft.id,
        name: cleanName,
        delay_seconds: cleanSeconds,
        preferred_protocol: delayDraft.preferred_protocol || 'debrid_direct',
      };
      const saved = await api.post<DelayProfileDto>('/api/arr/config/delay-profiles', payload, {
        query: { library: libraryParam },
      });
      const exists = delayProfiles.some((d) => d.id === saved.id);
      delayProfiles = exists
        ? delayProfiles.map((d) => (d.id === saved.id ? saved : d))
        : [...delayProfiles, saved];
      delayEditorOpen = false;
      toasts.success(`Delay profile "${saved.name}" saved.`);
    } catch (err) {
      delayError = extractError(err, 'Could not save delay profile. Check the name and try again.');
    } finally {
      savingDelay = false;
    }
  }

  async function handleDeleteDelayProfile(profile: DelayProfileDto): Promise<void> {
    delayError = '';
    deletingDelayId = profile.id;
    try {
      await api.del(`/api/arr/config/delay-profiles/${profile.id}`, {
        query: { library: libraryParam },
      });
      delayProfiles = delayProfiles.filter((d) => d.id !== profile.id);
      if (delayEditorOpen && delayDraft.id === profile.id) delayEditorOpen = false;
      toasts.success(`Delay profile "${profile.name}" deleted.`);
    } catch (err) {
      delayError = extractError(err, `Could not delete delay profile "${profile.name}".`);
    } finally {
      deletingDelayId = null;
    }
  }

  async function handleAddTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    tagError = '';
    const clean = newTagLabel.trim();
    if (!clean) {
      tagError = 'Tag label must not be empty.';
      return;
    }
    savingTag = true;
    try {
      const body: SaveTagRequest = { label: clean };
      const created = await api.post<TagDto>('/api/arr/config/tags', body, {
        query: { library: libraryParam },
      });
      if (!tags.some((t) => t.id === created.id)) tags = [...tags, created];
      newTagLabel = '';
      toasts.success(`Tag "${created.label}" ready.`);
    } catch (err) {
      tagError = extractError(err, 'Could not create tag. Verify the tag label and try again.');
    } finally {
      savingTag = false;
    }
  }

  function startRenameTag(tag: TagDto): void {
    editingTagId = tag.id;
    editingTagLabel = tag.label;
    tagError = '';
  }

  async function handleRenameTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingTagId === null) return;
    tagError = '';
    const clean = editingTagLabel.trim();
    if (!clean) {
      tagError = 'Tag label must not be empty.';
      return;
    }
    savingTag = true;
    try {
      const body: SaveTagRequest = { label: clean };
      const updated = await api.put<TagDto>(`/api/arr/config/tags/${editingTagId}`, body, {
        query: { library: libraryParam },
      });
      tags = tags.map((t) => (t.id === updated.id ? updated : t));
      editingTagId = null;
      editingTagLabel = '';
      toasts.success(`Tag renamed to "${updated.label}".`);
    } catch (err) {
      tagError = extractError(
        err,
        'Could not rename tag. Ensure no duplicate tag uses that label.',
      );
    } finally {
      savingTag = false;
    }
  }

  async function handleDeleteTag(tag: TagDto): Promise<void> {
    tagError = '';
    deletingTagId = tag.id;
    try {
      await api.del(`/api/arr/config/tags/${tag.id}`, { query: { library: libraryParam } });
      tags = tags.filter((t) => t.id !== tag.id);
      if (editingTagId === tag.id) editingTagId = null;
      toasts.success(`Tag "${tag.label}" deleted.`);
    } catch (err) {
      tagError = extractError(err, `Could not delete tag "${tag.label}".`);
    } finally {
      deletingTagId = null;
    }
  }

  function startEditCollection(col: CollectionDto): void {
    editingCollectionId = col.id;
    draftCollectionTitle = col.title;
    draftCollectionTmdb = col.tmdb_id !== null ? String(col.tmdb_id) : '';
    draftCollectionMovies = col.movie_ids.join(', ');
    collectionError = '';
  }

  async function handleSaveCollection(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingCollectionId === null) return;
    const cleanTitle = draftCollectionTitle.trim();
    if (!cleanTitle) {
      collectionError = 'Collection title must not be empty.';
      return;
    }
    const parsedTmdb = draftCollectionTmdb.trim()
      ? Number.parseInt(draftCollectionTmdb.trim(), 10)
      : null;
    const movieIds = draftCollectionMovies
      .split(',')
      .map((part) => Number.parseInt(part.trim(), 10))
      .filter((n) => Number.isFinite(n));
    savingCollection = true;
    collectionError = '';
    try {
      const payload: CollectionDto = {
        id: editingCollectionId,
        title: cleanTitle,
        tmdb_id: parsedTmdb !== null && Number.isFinite(parsedTmdb) ? parsedTmdb : null,
        movie_ids: movieIds,
      };
      const updated = await api.put<CollectionDto>(
        `/api/arr/config/collections/${editingCollectionId}`,
        payload,
        { query: { library: 'radarr' } },
      );
      collections = collections.map((c) => (c.id === updated.id ? updated : c));
      editingCollectionId = null;
      toasts.success(`Collection "${updated.title}" updated.`);
    } catch (err) {
      collectionError = extractError(err, 'Could not update collection.');
    } finally {
      savingCollection = false;
    }
  }
</script>

<aside class="secondary-col" aria-label="Delay profiles, tags, and engine diagnostics">
  <section class="hub-card" aria-labelledby="delay-profiles-heading">
    <div class="card-halftone" aria-hidden="true"></div>
    <header class="card-header">
      <div class="card-title-row">
        <span class="card-icon"><Hourglass size={18} aria-hidden="true" /></span>
        <h2 id="delay-profiles-heading">DELAY PROFILES</h2>
        <Badge variant="default" size="xs" text={String(delayProfiles.length)} />
      </div>
      <Button variant="ghost" size="sm" onclick={openNewDelayProfile}
        ><Plus size={16} aria-hidden="true" /> ADD</Button
      >
    </header>

    <div class="card-body">
      <p class="card-desc">
        Hold P2P fallbacks briefly when waiting for Fshare VIP or TorBox cached debrid uploads, or
        grab immediately at 0s.
      </p>

      {#if delayError}
        <div class="inline-alert danger" role="alert">
          <TriangleAlert size={16} aria-hidden="true" />
          <span class="alert-text">{delayError}</span>
        </div>
      {/if}

      {#if delayEditorOpen}
        <form class="sub-form" onsubmit={handleSaveDelayProfile}>
          <label class="field-col" for="delay-name">
            <span class="field-caption">PROFILE NAME</span>
            <input
              id="delay-name"
              class="cyber-input"
              type="text"
              bind:value={delayDraft.name}
              placeholder="e.g. Fshare VIP 30m Window"
              required
            />
          </label>
          <div class="two-col-fields">
            <label class="field-col" for="delay-proto">
              <span class="field-caption">PREFERRED PROTOCOL</span>
              <select
                id="delay-proto"
                class="cyber-select"
                bind:value={delayDraft.preferred_protocol}
              >
                {#each PROTOCOL_OPTIONS as opt (opt.value)}
                  <option value={opt.value}>{opt.label}</option>
                {/each}
              </select>
            </label>
            <label class="field-col" for="delay-seconds">
              <span class="field-caption">HOLD WINDOW (SECONDS)</span>
              <input
                id="delay-seconds"
                class="cyber-input"
                type="number"
                min="0"
                step="60"
                bind:value={delayDraft.delay_seconds}
              />
            </label>
          </div>
          <div class="sub-form-actions">
            <Button
              variant="ghost"
              size="sm"
              disabled={savingDelay}
              onclick={() => (delayEditorOpen = false)}>CANCEL</Button
            >
            <Button
              type="submit"
              variant="primary"
              size="sm"
              loading={savingDelay}
              disabled={savingDelay}
              ><Save size={16} aria-hidden="true" /> SAVE DELAY PROFILE</Button
            >
          </div>
        </form>
      {/if}

      {#if delayProfiles.length === 0}
        <p class="empty-line">No delay profiles configured. Instant grab applies by default.</p>
      {:else}
        <ul class="compact-list" aria-label="Configured delay profiles">
          {#each delayProfiles as dp (dp.id)}
            {@const proto = protocolMeta(dp.preferred_protocol)}
            <li class="compact-row delay-row">
              <div class="delay-row-head">
                <strong class="compact-title">{dp.name}</strong>
                <div class="compact-actions">
                  <Button variant="ghost" size="sm" onclick={() => openEditDelayProfile(dp)}
                    ><Pencil size={16} aria-hidden="true" /> Edit</Button
                  >
                  <Button
                    variant="danger"
                    size="sm"
                    loading={deletingDelayId === dp.id}
                    disabled={deletingDelayId === dp.id}
                    onclick={() => void handleDeleteDelayProfile(dp)}
                    ><Trash2 size={16} aria-hidden="true" />
                    Delete
                  </Button>
                </div>
              </div>
              <div class="compact-badges">
                <Badge variant={proto.badge} size="xs" text={proto.label} />
                <span class="mono-meta">{formatDelayWindow(dp.delay_seconds)}</span>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </section>

  <section class="hub-card" aria-labelledby="tags-heading">
    <div class="card-halftone" aria-hidden="true"></div>
    <header class="card-header">
      <div class="card-title-row">
        <span class="card-icon"><Tag size={18} aria-hidden="true" /></span>
        <h2 id="tags-heading">REUSABLE LIBRARY TAGS</h2>
        <Badge variant="default" size="xs" text={String(tags.length)} />
      </div>
    </header>

    <div class="card-body">
      <p class="card-desc">
        Shared labels across movies, TV series, indexers, and automation rules.
      </p>

      <form class="inline-add-form" onsubmit={handleAddTag}>
        <label class="sr-only" for="new-tag-input">New tag label</label>
        <input
          id="new-tag-input"
          class="cyber-input"
          type="text"
          bind:value={newTagLabel}
          placeholder="e.g. viet-vip, anime-4k, kids"
          autocomplete="off"
        />
        <Button
          type="submit"
          variant="primary"
          size="sm"
          loading={savingTag && editingTagId === null}
          disabled={savingTag}><Plus size={16} aria-hidden="true" /> ADD TAG</Button
        >
      </form>

      {#if tagError}
        <div class="inline-alert danger" role="alert">
          <TriangleAlert size={16} aria-hidden="true" />
          <span class="alert-text">{tagError}</span>
        </div>
      {/if}

      {#if editingTagId !== null}
        <form class="sub-form" onsubmit={handleRenameTag}>
          <label class="field-col" for="rename-tag-input">
            <span class="field-caption">RENAME TAG #{editingTagId}</span>
            <input
              id="rename-tag-input"
              class="cyber-input"
              type="text"
              bind:value={editingTagLabel}
              required
            />
          </label>
          <div class="sub-form-actions">
            <Button
              variant="ghost"
              size="sm"
              disabled={savingTag}
              onclick={() => (editingTagId = null)}>CANCEL</Button
            >
            <Button
              type="submit"
              variant="primary"
              size="sm"
              loading={savingTag}
              disabled={savingTag}><Check size={16} aria-hidden="true" /> RENAME</Button
            >
          </div>
        </form>
      {/if}

      {#if tags.length === 0}
        <p class="empty-line">No reusable tags created yet.</p>
      {:else}
        <ul class="tag-matrix" aria-label="Configured tags">
          {#each tags as tag (tag.id)}
            <li class="tag-chip" class:editing={editingTagId === tag.id}>
              <span class="tag-hash">#</span>
              <span class="tag-name">{tag.label}</span>
              <Tooltip text={`Rename ${tag.label}`}>
                <button
                  type="button"
                  class="tag-icon-btn"
                  aria-label={`Rename tag ${tag.label}`}
                  onclick={() => startRenameTag(tag)}
                >
                  <Pencil size={16} aria-hidden="true" />
                </button>
              </Tooltip>
              <Tooltip text={`Delete ${tag.label}`}>
                <button
                  type="button"
                  class="tag-icon-btn danger"
                  aria-label={`Delete tag ${tag.label}`}
                  disabled={deletingTagId === tag.id}
                  onclick={() => void handleDeleteTag(tag)}
                >
                  <X size={18} aria-hidden="true" />
                </button>
              </Tooltip>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </section>

  {#if mediaScope === 'movie' && collections.length > 0}
    <section class="hub-card" aria-labelledby="collections-heading">
      <div class="card-halftone" aria-hidden="true"></div>
      <header class="card-header">
        <div class="card-title-row">
          <span class="card-icon"><FolderHeart size={18} aria-hidden="true" /></span>
          <h2 id="collections-heading">TMDB MOVIE COLLECTIONS</h2>
          <Badge variant="purple" size="xs" text={String(collections.length)} />
        </div>
      </header>

      <div class="card-body">
        {#if collectionError}
          <div class="inline-alert danger" role="alert">
            <TriangleAlert size={16} aria-hidden="true" />
            <span class="alert-text">{collectionError}</span>
          </div>
        {/if}

        {#if editingCollectionId !== null}
          <form class="sub-form" onsubmit={handleSaveCollection}>
            <label class="field-col" for="col-title-input">
              <span class="field-caption">COLLECTION TITLE</span>
              <input
                id="col-title-input"
                class="cyber-input"
                bind:value={draftCollectionTitle}
                required
              />
            </label>
            <div class="two-col-fields">
              <label class="field-col" for="col-tmdb-input">
                <span class="field-caption">TMDB ID</span>
                <input id="col-tmdb-input" class="cyber-input" bind:value={draftCollectionTmdb} />
              </label>
              <label class="field-col" for="col-movies-input">
                <span class="field-caption">MOVIE IDS</span>
                <input
                  id="col-movies-input"
                  class="cyber-input"
                  bind:value={draftCollectionMovies}
                />
              </label>
            </div>
            <div class="sub-form-actions">
              <Button
                variant="ghost"
                size="sm"
                disabled={savingCollection}
                onclick={() => (editingCollectionId = null)}>CANCEL</Button
              >
              <Button
                type="submit"
                variant="primary"
                size="sm"
                loading={savingCollection}
                disabled={savingCollection}>SAVE</Button
              >
            </div>
          </form>
        {/if}

        <ul class="compact-list">
          {#each collections as col (col.id)}
            <li class="compact-row">
              <div class="compact-row-main">
                <strong class="compact-title">{col.title}</strong>
                <span class="mono-meta">
                  {col.tmdb_id !== null ? `TMDB ${col.tmdb_id} · ` : ''}{col.movie_ids.length}
                  {col.movie_ids.length === 1 ? 'movie' : 'movies'}
                </span>
              </div>
              <Button variant="ghost" size="sm" onclick={() => startEditCollection(col)}
                ><Pencil size={16} aria-hidden="true" /> Edit</Button
              >
            </li>
          {/each}
        </ul>
      </div>
    </section>
  {/if}

  <section class="hub-card" aria-labelledby="engine-health-heading">
    <div class="card-halftone" aria-hidden="true"></div>
    <header class="card-header">
      <div class="card-title-row">
        <span class="card-icon"><Activity size={18} aria-hidden="true" /></span>
        <h2 id="engine-health-heading">ENGINE HEALTH &amp; DIAGNOSTICS</h2>
        {#if health.length === 0}
          <Badge variant="success" size="xs" text="HEALTHY" />
        {:else}
          <Badge
            variant="warning"
            size="xs"
            text={`${health.length} NOTICE${health.length === 1 ? '' : 'S'}`}
          />
        {/if}
      </div>
    </header>

    <div class="card-body">
      {#if health.length === 0}
        <div class="health-ok">
          <CircleCheck size={16} aria-hidden="true" />
          <span>
            All {mediaScope === 'movie' ? 'Radarr-Lite movie' : 'Sonarr-Lite series'} root folder and
            quality profile checks passed.
          </span>
        </div>
      {:else}
        <ul class="health-list">
          {#each health as issue (issue.source + issue.message)}
            <li
              class="health-item"
              class:is-error={issue.kind === 'error'}
              class:is-warning={issue.kind !== 'error'}
            >
              <div class="health-top">
                <Badge
                  variant={issue.kind === 'error' ? 'danger' : 'warning'}
                  size="xs"
                  text={issue.kind.toUpperCase()}
                />
                <span class="health-source">{issue.source}</span>
              </div>
              <p class="health-msg">{issue.message}</p>
            </li>
          {/each}
        </ul>
      {/if}

      {#if engineStatus.length > 0}
        <div class="runtime-footer">
          {#each engineStatus as st (st.version + (st.branch ?? ''))}
            <span class="mono-meta">
              FLASHARR CORE v{st.version}{st.branch ? ` · ${st.branch}` : ''}{st.os
                ? ` · ${st.os}`
                : ''}
            </span>
          {/each}
        </div>
      {/if}
    </div>
  </section>
</aside>

<style>
  .secondary-col,
  .hub-card,
  .card-body,
  .field-col,
  .compact-row-main,
  .sub-form,
  .health-item {
    display: flex;
    flex-direction: column;
  }

  .secondary-col {
    gap: var(--cui-space-md);
    min-width: 0;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .hub-card {
    position: relative;
    min-width: 0;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .card-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
  }

  .hub-card > :not(.card-halftone) {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .card-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.7rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .card-title-row,
  .inline-add-form,
  .inline-alert,
  .compact-badges,
  .health-top,
  .runtime-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .card-icon {
    color: var(--cui-primary);
    font-size: 1.1rem;
    flex-shrink: 0;
  }

  .card-title-row h2 {
    margin: 0;
    font: 800 0.76rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .card-body {
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
  }

  .card-desc {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .inline-add-form .cyber-input {
    flex: 1;
    min-width: 170px;
  }

  .cyber-input,
  .cyber-select {
    width: 100%;
    min-height: 40px;
    padding: 0.5rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .cyber-input:focus-visible,
  .cyber-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .field-col {
    gap: 5px;
    min-width: 0;
  }

  .field-caption {
    font: 700 0.66rem var(--cui-font-mono);
    letter-spacing: 0.1em;
    color: var(--cui-text-tertiary);
  }

  .inline-alert {
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    font-size: var(--cui-text-xs);
  }

  .inline-alert.danger {
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .alert-text {
    flex: 1 1 160px;
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
  }

  .compact-list,
  .health-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .compact-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-surface, 10px);
  }

  .compact-row.delay-row {
    flex-direction: column;
    align-items: stretch;
    gap: var(--cui-space-xs);
  }

  .delay-row-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .compact-row-main {
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .compact-title {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .compact-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .mono-meta {
    font: 0.7rem/1.4 var(--cui-font-mono);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .sub-form {
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    border-radius: var(--cui-radius-surface, 10px);
  }

  .two-col-fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--cui-space-xs);
  }

  .sub-form-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  .tag-matrix {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tag-chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 36px;
    min-width: 0;
    max-width: 100%;
    padding: 0 0.25rem 0 0.65rem;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    font: 0.76rem var(--cui-font-mono);
    color: var(--cui-text-primary);
  }

  .tag-chip.editing {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-1));
  }

  .tag-hash {
    color: var(--cui-primary);
    font-weight: 800;
    flex-shrink: 0;
  }

  .tag-name {
    margin-right: 4px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .tag-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tag-icon-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-2);
  }

  .tag-icon-btn.danger:hover:not(:disabled) {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
  }

  .empty-line,
  .health-msg {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-tertiary);
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .health-ok {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    min-width: 0;
    padding: 0.6rem 0.75rem;
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .health-ok :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }

  .health-item {
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    padding: 0.6rem 0.75rem;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .health-item.is-warning {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 7%, var(--cui-surface-1));
  }

  .health-item.is-error {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
  }

  .health-source {
    font: 0.7rem/1.35 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    min-width: 0;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .health-msg {
    color: var(--cui-text-primary);
  }

  .runtime-footer {
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-glass-border);
  }

  @media (max-width: 960px) {
    .two-col-fields {
      grid-template-columns: 1fr;
    }
  }
</style>
