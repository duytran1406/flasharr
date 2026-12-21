<script lang="ts">
  import {
    Bookmark,
    ChevronDown,
    ChevronUp,
    TextSearch,
    ListX,
    Search,
    Trash2,
  } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import type { TMDBEpisode, TMDBSeasonDetails, TMDBTVShowDetails } from '$lib/services/tmdb';
  import { formatDiskSize } from '$lib/stores/arr';
  import { ui } from '$lib/stores/ui.svelte';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import DeleteFileDialog from './DeleteFileDialog.svelte';
  import { episodeKey, realExternalId } from './libraryCrud';
  import { tvArrController } from './libraryTitleController.svelte';

  interface Props {
    tv: TMDBTVShowDetails | null;
    seasonDetails: TMDBSeasonDetails | null;
    selectedSeason?: number | null;
    loading: boolean;
    loadingSeason: boolean;
    onSeasonChange: (season: number) => void;
    onEpisodeSearch: (episode: TMDBEpisode) => void;
    /** true = in library, false = missing, null/undefined = unknown */
    getEpisodeAcquisition: (season: number, episode: number) => boolean | null | undefined;
    /** Library id when the series is tracked; enables monitoring, file and subtitle controls. */
    librarySeriesId?: number | null;
    /** Called after a file is deleted so the page can refresh on-disk badges. */
    onFilesChanged?: () => void;
  }

  let {
    tv,
    seasonDetails,
    selectedSeason = $bindable(),
    loading,
    loadingSeason,
    onSeasonChange,
    onEpisodeSearch,
    getEpisodeAcquisition,
    librarySeriesId = null,
    onFilesChanged,
  }: Props = $props();

  const managed = $derived(
    librarySeriesId !== null && librarySeriesId > 0 && tvArrController.titleId === librarySeriesId,
  );

  interface EpisodeTarget {
    season: number;
    episode: number;
    label: string;
    fileId: number | null;
    path: string | null;
  }

  let deleteTarget = $state<EpisodeTarget | null>(null);
  let subtitleTarget = $state<EpisodeTarget | null>(null);
  let collapsedActive = $state(false);

  const regularSeasons = $derived((tv?.seasons ?? []).filter((s) => s.season_number > 0));

  function targetFor(episode: TMDBEpisode): EpisodeTarget {
    const key = episodeKey(episode.season_number, episode.episode_number);
    const info = tvArrController.episodeFiles[key];
    return {
      season: episode.season_number,
      episode: episode.episode_number,
      label: `${key} · ${episode.name}`,
      fileId: info?.fileId ?? null,
      path: info?.path ?? null,
    };
  }

  async function confirmDeleteFile() {
    if (!deleteTarget?.fileId) return;
    if (await tvArrController.deleteFile(deleteTarget.fileId, deleteTarget.label)) {
      deleteTarget = null;
      onFilesChanged?.();
    }
  }

  const dateFormatter = new Intl.DateTimeFormat(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });

  function isReleased(episode: TMDBEpisode): boolean {
    if (!episode.air_date) return false;
    return new Date(episode.air_date) <= new Date();
  }

  function formatAirDate(dateStr?: string | null): string {
    if (!dateStr) return 'TBA';
    const parsed = new Date(dateStr);
    if (Number.isNaN(parsed.getTime())) return 'TBA';
    return dateFormatter.format(parsed);
  }

  function handleSeasonSelect(e: Event & { currentTarget: HTMLSelectElement }) {
    const season = Number(e.currentTarget.value);
    collapsedActive = false;
    selectedSeason = season;
    onSeasonChange(season);
  }

  function toggleSeasonAccordion(seasonNum: number) {
    if (selectedSeason === seasonNum) {
      collapsedActive = !collapsedActive;
    } else {
      collapsedActive = false;
      selectedSeason = seasonNum;
      onSeasonChange(seasonNum);
    }
  }

  function openInteractiveSeasonSearch(seasonNum: number) {
    if (!tv) return;
    const yearStr = tv.first_air_date ? tv.first_air_date.slice(0, 4) : undefined;
    const cleanTmdb = realExternalId(tv.id);
    const cleanTvdb = realExternalId(tv.external_ids?.tvdb_id);
    ui.openSmartSearch(
      {
        tmdbId: cleanTmdb ? String(cleanTmdb) : '',
        tvdbId: cleanTvdb ? String(cleanTvdb) : undefined,
        imdbId: tv.external_ids?.imdb_id || (managed ? tvArrController.imdbId : null) || undefined,
        type: 'tv',
        title: tv.name,
        year: yearStr,
        season: seasonNum,
      },
      {
        mode: 'season',
        context: {
          source: 'tv-season-header',
          tmdbId: cleanTmdb ?? undefined,
        },
      },
    );
  }

  function seasonSummaryFor(seasonNum: number, fallbackTotal: number) {
    const summary = managed
      ? tvArrController.seasonSummaries.find((s) => s.season_number === seasonNum)
      : null;
    if (summary) {
      return {
        acquired: summary.episode_file_count,
        total: summary.episode_count || fallbackTotal,
        sizeBytes: summary.size_on_disk,
        tracked: true,
      };
    }
    if (selectedSeason === seasonNum && seasonDetails) {
      let acquired = 0;
      let tracked = false;
      for (const ep of seasonDetails.episodes) {
        const acq = getEpisodeAcquisition(ep.season_number, ep.episode_number);
        if (acq === true) {
          acquired += 1;
          tracked = true;
        } else if (acq === false) {
          tracked = true;
        }
      }
      if (tracked) {
        return {
          acquired,
          total: seasonDetails.episodes.length || fallbackTotal,
          sizeBytes: 0,
          tracked: true,
        };
      }
    }
    return {
      acquired: 0,
      total: fallbackTotal,
      sizeBytes: 0,
      tracked: false,
    };
  }
</script>

<section class="seasons-section">
  <div class="section-header">
    <h2 class="section-label">Seasons</h2>

    {#if !loading && tv && regularSeasons.length > 1}
      <select
        class="season-selector"
        aria-label="Select season"
        value={selectedSeason}
        onchange={handleSeasonSelect}
      >
        {#each regularSeasons as season (season.season_number)}
          <option value={season.season_number}>Season {season.season_number}</option>
        {/each}
      </select>
    {/if}
  </div>

  {#if loading}
    <div class="accordions-stack">
      {#each [1, 2] as idx (idx)}
        <div class="season-accordion skeleton-bg">
          <div class="skeleton" style="height: 2.25rem; width: 100%"></div>
        </div>
      {/each}
    </div>
  {:else if regularSeasons.length > 0}
    <div class="accordions-stack">
      {#each regularSeasons as season (season.season_number)}
        {@const sn = season.season_number}
        {@const isExpanded = selectedSeason === sn && !collapsedActive}
        {@const monState = managed
          ? (tvArrController.knownMonitorState(sn) ?? tvArrController.monitored)
          : undefined}
        {@const stats = seasonSummaryFor(sn, season.episode_count)}
        <div class="season-accordion" class:is-expanded={isExpanded}>
          <div class="season-acc-header">
            {#if managed}
              <button
                type="button"
                class="bookmark-btn"
                class:is-on={monState !== false}
                aria-pressed={monState !== false}
                aria-label={monState !== false ? `Unmonitor Season ${sn}` : `Monitor Season ${sn}`}
                title={monState !== false ? 'Season monitored' : 'Season unmonitored'}
                disabled={tvArrController.monitorBusyKey !== null}
                onclick={() => tvArrController.setSeasonMonitored(sn, monState === false)}
              >
                <Bookmark
                  size={18}
                  fill={monState !== false ? 'currentColor' : 'none'}
                  aria-hidden="true"
                />
              </button>
            {/if}

            <button
              type="button"
              class="season-acc-toggle"
              aria-expanded={isExpanded}
              onclick={() => toggleSeasonAccordion(sn)}
            >
              <span class="season-title">Season {sn}</span>
              {#if stats.tracked}
                <Badge
                  variant={stats.total > 0 && stats.acquired >= stats.total
                    ? 'success'
                    : monState !== false
                      ? 'warning'
                      : 'default'}
                  size="xs"
                >
                  {stats.acquired} / {stats.total}
                </Badge>
              {:else if stats.total > 0}
                <Badge variant="default" size="xs">
                  {stats.total}
                  {stats.total === 1 ? 'Episode' : 'Episodes'}
                </Badge>
              {/if}

              {#if stats.sizeBytes > 0}
                <span class="season-size">{formatDiskSize(stats.sizeBytes)}</span>
              {/if}

              <span class="acc-chevron" aria-hidden="true"
                >{#if isExpanded}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}</span
              >
            </button>

            <div class="season-acc-actions">
              {#if managed}
                <button
                  type="button"
                  class="icon-action-btn"
                  disabled={tvArrController.searching}
                  aria-label={`Automatic search Season ${sn}`}
                  title={`Automatic search Season ${sn}`}
                  onclick={() => tvArrController.autoSearch({ season: sn })}
                >
                  <Search size={16} aria-hidden="true" />
                </button>
              {/if}
              <button
                type="button"
                class="icon-action-btn"
                aria-label={`Interactive search Season ${sn}`}
                title={`Interactive search Season ${sn} (Smart Search)`}
                onclick={() => openInteractiveSeasonSearch(sn)}
              >
                <TextSearch size={16} aria-hidden="true" />
              </button>
            </div>
          </div>

          {#if isExpanded}
            <div class="episodes-list">
              {#if loadingSeason}
                <div class="episodes-loading">
                  <div class="skeleton skeleton-row"></div>
                  <div class="skeleton skeleton-row"></div>
                  <div class="skeleton skeleton-row"></div>
                </div>
              {:else if seasonDetails && seasonDetails.season_number === sn && seasonDetails.episodes.length > 0}
                <div class="ep-table-head" aria-hidden="true">
                  <span class="col-num">#</span>
                  <span class="col-title">Title</span>
                  <span class="col-air">Air Date</span>
                  <span class="col-status">Status</span>
                  <span class="col-actions">Actions</span>
                </div>

                {#each seasonDetails.episodes as episode (episode.id ?? episode.episode_number)}
                  {@const released = isReleased(episode)}
                  {@const acq = getEpisodeAcquisition(
                    episode.season_number,
                    episode.episode_number,
                  )}
                  {@const fileInfo = managed
                    ? tvArrController.episodeFiles[
                        episodeKey(episode.season_number, episode.episode_number)
                      ]
                    : undefined}
                  {@const catalogFile = managed
                    ? tvArrController.fileForEpisode(episode.season_number, episode.episode_number)
                    : null}
                  {@const epMonitor = managed
                    ? (tvArrController.knownMonitorState(
                        episode.season_number,
                        episode.episode_number,
                      ) ?? monState)
                    : undefined}
                  <div class="ep-table-row" class:is-unreleased={!released}>
                    <div class="col-num">
                      {#if managed}
                        <button
                          type="button"
                          class="ep-bookmark-btn"
                          class:is-on={epMonitor !== false}
                          aria-pressed={epMonitor !== false}
                          aria-label={epMonitor !== false
                            ? `Unmonitor S${String(sn).padStart(2, '0')}E${String(episode.episode_number).padStart(2, '0')}`
                            : `Monitor S${String(sn).padStart(2, '0')}E${String(episode.episode_number).padStart(2, '0')}`}
                          disabled={tvArrController.monitorBusyKey !== null}
                          onclick={() =>
                            tvArrController.setEpisodeMonitored(
                              episode.season_number,
                              episode.episode_number,
                              epMonitor === false,
                            )}
                        >
                          <Bookmark
                            size={18}
                            fill={epMonitor !== false ? 'currentColor' : 'none'}
                            aria-hidden="true"
                          />
                        </button>
                      {/if}
                      <span class="ep-num-text">{episode.episode_number}</span>
                    </div>

                    <div class="col-title">
                      <span class="episode-name">{episode.name}</span>
                      {#if episode.overview}
                        <p class="episode-overview" title={episode.overview}>{episode.overview}</p>
                      {/if}
                      {#if fileInfo?.fileId ?? catalogFile?.id}
                        <div class="ep-tracks-inline">
                          <MediaTracksBadges
                            fileId={fileInfo?.fileId ?? catalogFile?.id ?? null}
                            hasFile
                            compact
                            onOpenModal={() => (subtitleTarget = targetFor(episode))}
                          />
                        </div>
                      {/if}
                    </div>

                    <div class="col-air">
                      <span class="air-label">Air date: </span><span
                        >{formatAirDate(episode.air_date)}</span
                      >
                    </div>

                    <div class="col-status">
                      {#if !released}
                        <Badge variant="default" size="xs" noDot>Unaired</Badge>
                      {:else if acq === true}
                        {#if catalogFile?.quality_name}
                          <Badge variant="quality" size="xs">{catalogFile.quality_name}</Badge>
                        {:else}
                          <Badge variant="success" size="xs">On Disk</Badge>
                        {/if}
                      {:else if acq === false}
                        <Badge variant={epMonitor !== false ? 'warning' : 'default'} size="xs">
                          Missing
                        </Badge>
                      {/if}
                    </div>

                    <div class="col-actions">
                      {#if managed && released}
                        <button
                          type="button"
                          class="icon-action-btn"
                          disabled={tvArrController.searching}
                          aria-label={`Automatic search Season ${episode.season_number} Episode ${episode.episode_number}`}
                          title="Automatic search episode"
                          onclick={() =>
                            tvArrController.autoSearch({
                              season: episode.season_number,
                              episode: episode.episode_number,
                            })}
                        >
                          <Search size={16} aria-hidden="true" />
                        </button>
                      {/if}
                      {#if released}
                        <button
                          type="button"
                          class="icon-action-btn"
                          aria-label={`Find release for Season ${episode.season_number} Episode ${episode.episode_number}: ${episode.name}`}
                          title="Interactive Search (Smart Search)"
                          onclick={() => onEpisodeSearch(episode)}
                        >
                          <TextSearch size={16} aria-hidden="true" />
                        </button>
                      {/if}
                      {#if managed && fileInfo?.fileId}
                        <button
                          type="button"
                          class="icon-action-btn danger"
                          aria-label={`Delete file for Season ${episode.season_number} Episode ${episode.episode_number}`}
                          title="Delete episode file from disk"
                          onclick={() => (deleteTarget = targetFor(episode))}
                        >
                          <Trash2 size={16} aria-hidden="true" />
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              {:else}
                <div class="episodes-empty">
                  <ListX size={24} aria-hidden="true" />
                  <p>No episodes listed for this season yet.</p>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {:else}
    <div class="episodes-list">
      <div class="episodes-empty">
        <ListX size={24} aria-hidden="true" />
        <p>No seasons available yet.</p>
      </div>
    </div>
  {/if}
</section>

{#if managed}
  <DeleteFileDialog
    open={deleteTarget !== null}
    label={deleteTarget?.label ?? ''}
    path={deleteTarget?.path ?? null}
    busy={tvArrController.deletingFileId !== null}
    monitored={tvArrController.monitored}
    onCancel={() => (deleteTarget = null)}
    onConfirm={confirmDeleteFile}
  />
  <SubtitleModal
    open={subtitleTarget !== null}
    onClose={() => (subtitleTarget = null)}
    title={subtitleTarget ? `${tv?.name ?? 'Series'} · ${subtitleTarget.label}` : 'Subtitles'}
    fileId={subtitleTarget?.fileId ?? null}
    seriesId={librarySeriesId}
    season={subtitleTarget?.season ?? null}
    episode={subtitleTarget?.episode ?? null}
    hasFile={Boolean(subtitleTarget?.fileId)}
  />
{/if}

<style>
  .skeleton-bg,
  .skeleton {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg::after,
  .skeleton::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .seasons-section {
    margin-bottom: 0;
  }
  .section-header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem 1rem;
    margin-bottom: 1rem;
  }
  .section-label {
    font: 650 var(--cui-text-lg)/1.3 var(--cui-font-heading);
    margin: 0;
    color: var(--cui-text-primary);
  }
  .season-selector {
    min-height: var(--cui-touch-min);
    max-width: 100%;
    padding: 0.35rem 0.85rem;
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-base);
    cursor: pointer;
  }
  .accordions-stack {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }
  .season-accordion {
    container-type: inline-size;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    overflow: hidden;
  }
  .season-accordion.is-expanded {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
  }
  .season-acc-header {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 0.85rem;
    background: var(--cui-surface-2);
  }
  .season-accordion.is-expanded .season-acc-header {
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .bookmark-btn,
  .ep-bookmark-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-control, 6px);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .bookmark-btn.is-on,
  .ep-bookmark-btn.is-on {
    color: var(--cui-primary);
  }
  @media (hover: hover) and (pointer: fine) {
    .bookmark-btn:hover:not(:disabled),
    .ep-bookmark-btn:hover:not(:disabled) {
      color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }
  }
  .season-acc-toggle {
    flex: 1 1 10rem;
    min-width: 0;
    min-height: var(--cui-touch-min);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.65rem;
    padding: 0 0.25rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
  }
  .season-title {
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    font-weight: 800;
  }
  .season-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .acc-chevron {
    flex-shrink: 0;
    display: inline-flex;
    margin-inline-start: auto;
    font-size: 19px;
    color: var(--cui-text-secondary);
  }
  .season-acc-actions {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .icon-action-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  @media (hover: hover) and (pointer: fine) {
    .icon-action-btn:hover:not(:disabled) {
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    }
  }
  @media (hover: hover) and (pointer: fine) {
    .icon-action-btn.danger:hover:not(:disabled) {
      color: var(--cui-danger);
      border-color: color-mix(in srgb, var(--cui-danger) 50%, var(--cui-glass-border));
    }
  }
  .episodes-list {
    display: flex;
    flex-direction: column;
  }
  .episodes-loading {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.85rem;
  }
  .skeleton-row {
    height: 44px;
    border-radius: var(--cui-radius-control, 6px);
  }
  .ep-table-head {
    display: grid;
    grid-template-columns: 4.25rem minmax(0, 1fr) 6.5rem 6rem 8.75rem;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 40%, var(--cui-surface-1));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .ep-table-row {
    display: grid;
    grid-template-columns: 4.25rem minmax(0, 1fr) 6.5rem 6rem 8.75rem;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .ep-table-row:last-child {
    border-bottom: none;
  }
  @media (hover: hover) {
    .ep-table-row:hover {
      background: var(--cui-surface-hover);
    }
  }

  .col-num {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.78rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
  }
  .col-title {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .episode-name {
    font-size: 0.88rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .episode-overview {
    margin: 0;
    font-size: 0.77rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .ep-tracks-inline {
    margin-top: 2px;
  }
  .col-air {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .col-status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .col-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }
  .episodes-empty {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 1.25rem 1rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.8rem;
  }
  .episodes-empty p {
    margin: 0;
  }
  @media (pointer: fine) and (min-width: 769px) {
    .ep-bookmark-btn,
    .ep-table-row .icon-action-btn {
      width: 32px;
      height: 32px;
    }
  }
  .air-label {
    display: none;
  }
  .col-status :global(.badge) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  @container (max-width: 38rem) {
    .ep-table-head {
      display: none;
    }
    .ep-table-row {
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-areas: 'code title status' 'air air actions';
      gap: 0.25rem 0.5rem;
      padding: 0.5rem;
    }
    .col-num {
      grid-area: code;
    }
    .col-title {
      grid-area: title;
    }
    .col-air {
      grid-area: air;
    }
    .col-status {
      grid-area: status;
      justify-content: flex-end;
    }
    .col-actions {
      grid-area: actions;
    }
    .air-label {
      display: inline;
    }
  }
  @container (max-width: 31rem) {
    .ep-table-row {
      grid-template-columns: minmax(0, 1fr) minmax(0, 8.75rem);
      grid-template-areas: 'code status' 'title title' 'air actions';
    }
  }
  .season-accordion button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .season-accordion button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .icon-action-btn.danger {
    color: var(--cui-danger);
  }

  @container (max-width: 22rem) {
    .season-acc-header {
      padding: 0.5rem;
      gap: 0.25rem;
    }
    .season-acc-toggle {
      gap: 0.375rem;
    }
    .season-acc-actions {
      width: 100%;
      justify-content: flex-end;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-bg::after,
    .skeleton::after,
    .icon-action-btn,
    .ep-table-row {
      animation: none;
      transition: none;
    }
  }
</style>
