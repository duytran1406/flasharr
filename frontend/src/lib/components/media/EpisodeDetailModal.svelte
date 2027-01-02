<script lang="ts">
  import {
    Bookmark,
    Copy,
    FilePenLine,
    Languages,
    Search,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal, Tag } from '@media-set/core-ui';
  import type { EpisodeDto } from '$lib/api/generated/EpisodeDto';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import DubbingStatusBadge from '$lib/components/dubbing/DubbingStatusBadge.svelte';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import { formatPlacedKind, isFutureEpisode } from '$lib/services/libraryCrud';
  import { formatDiskSize } from '$lib/stores/arr';
  import { subtitlesStore, summarizeMediaTracks } from '$lib/stores/subtitles.svelte';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    open: boolean;
    episode: EpisodeDto | null;
    file?: LibraryFileDto | null;
    seriesTitle: string;
    monitored: boolean;
    busy?: boolean;
    canDub?: boolean;
    onClose: () => void;
    onToggleMonitor: () => void;
    onSmartSearch: () => void;
    onLocalization: () => void;
    onDeleteFile: () => void;
  }

  let {
    open,
    episode,
    file = null,
    seriesTitle,
    monitored,
    busy = false,
    canDub = false,
    onClose,
    onToggleMonitor,
    onSmartSearch,
    onLocalization,
    onDeleteFile,
  }: Props = $props();

  const epCode = $derived(
    episode
      ? `S${String(episode.season).padStart(2, '0')}E${String(episode.episode).padStart(2, '0')}`
      : '',
  );
  const epFileId = $derived.by(() => {
    const raw = episode?.file_id;
    if (raw === null || raw === undefined) return null;
    const n = Number(raw);
    return Number.isFinite(n) && n > 0 ? n : null;
  });
  const isUpcoming = $derived(Boolean(episode && !episode.has_file && isFutureEpisode(episode.air_date)));
  const tracks = $derived(subtitlesStore.getFileTracks(epFileId));
  const summary = $derived(summarizeMediaTracks(tracks, episode?.quality_name ?? null));

  const viLabel = $derived.by(() => {
    if (!episode?.has_file) return 'Unavailable';
    if (summary.vi.kind === 'both') return 'Embedded + Sidecar';
    if (summary.vi.kind === 'sidecar') return 'Sidecar ready';
    if (summary.vi.kind === 'embedded') return 'Embedded ready';
    return 'Missing';
  });

  function formatAirDate(ts: bigint | number | null | undefined): string {
    if (ts === null || ts === undefined) return 'TBA';
    const ms = Number(ts);
    if (!Number.isFinite(ms) || ms <= 0) return 'TBA';
    const date = ms < 1e12 ? new Date(ms * 1000) : new Date(ms);
    return date.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  }

  function formatImportedDate(ms: number): string {
    if (!Number.isFinite(ms) || ms <= 0) return 'Unknown date';
    return new Date(ms).toLocaleDateString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  async function copyPath(path: string) {
    try {
      await navigator.clipboard.writeText(path);
      toasts.success('Copied path to clipboard');
    } catch {
      toasts.error('Could not copy path');
    }
  }
</script>

<Modal
  {open}
  {onClose}
  maxWidth="760px"
  ariaLabel={episode ? `Episode details for ${seriesTitle} ${epCode}` : 'Episode details'}
>
  {#snippet header()}
    <div class="epd-head">
      <div class="epd-title-row">
        {#if epCode}
          <Badge variant="episode" size="xs">{epCode}</Badge>
        {/if}
        <h2 class="modal-title">{episode?.title || 'TBA'}</h2>
      </div>
      <div class="epd-meta-row">
        <span class="epd-series">{seriesTitle}</span>
        {#if episode?.air_date}
          <span class="epd-dot" aria-hidden="true">·</span>
          <span class="epd-date">{formatAirDate(episode.air_date)}</span>
        {/if}
      </div>
    </div>
    <div class="epd-head-actions">
      <button
        type="button"
        class="cui-icon-button epd-mon-btn"
        class:is-on={monitored}
        aria-pressed={monitored}
        aria-label={monitored ? `Unmonitor ${epCode}` : `Monitor ${epCode}`}
        title={monitored ? 'Monitored' : 'Unmonitored'}
        disabled={busy}
        onclick={onToggleMonitor}
      >
        <Bookmark size={18} fill={monitored ? 'currentColor' : 'none'} aria-hidden="true" />
      </button>
      <button type="button" class="cui-icon-button" aria-label="Close episode details" onclick={onClose}>
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if episode}
    <div class="epd-body">
      <p class="epd-overview">
        {episode.overview?.trim() || 'No episode overview available.'}
      </p>

      <!-- Watch readiness strip -->
      <section class="epd-readiness" aria-label="Episode readiness">
        <div class="epd-tile">
          <span class="epd-tile-label">Video</span>
          {#if episode.has_file}
            <strong class="epd-tile-value">
              {episode.quality_name || 'On Disk'}
            </strong>
            <span class="epd-tile-sub">
              {episode.cutoff_met ? 'Cutoff Met' : 'Upgrade Wanted'}
            </span>
          {:else if isUpcoming}
            <strong class="epd-tile-value">Unaired</strong>
            <span class="epd-tile-sub">{formatAirDate(episode.air_date)}</span>
          {:else}
            <strong class="epd-tile-value is-warn">Missing</strong>
            <span class="epd-tile-sub">No file on disk</span>
          {/if}
        </div>

        <div class="epd-tile">
          <span class="epd-tile-label">Vietnamese Sub</span>
          <strong class="epd-tile-value" class:is-ok={episode.has_file && summary.vi.kind !== 'missing'}>
            {viLabel}
          </strong>
          <span class="epd-tile-sub">
            {episode.has_file ? summary.vi.badgeText : 'Requires video file'}
          </span>
        </div>

        {#if canDub}
          <div class="epd-tile">
            <span class="epd-tile-label">Vietnamese Dub</span>
            <div class="epd-dub-slot">
              {#if episode.has_file && episode.file_path}
                <DubbingStatusBadge path={episode.file_path} compact={false} showMissing={true} />
              {:else}
                <span class="epd-tile-sub">Requires video file</span>
              {/if}
            </div>
          </div>
        {/if}
      </section>

      <!-- File & Media Streams -->
      {#if episode.has_file}
        <section class="epd-section" aria-label="File and media streams">
          <h3 class="epd-section-title">File &amp; Streams</h3>

          {#if episode.file_path}
            <div class="epd-path-row">
              <code class="epd-path" title={episode.file_path}>{episode.file_path}</code>
              <button
                type="button"
                class="cui-icon-button"
                aria-label="Copy episode file path"
                title="Copy full path"
                onclick={() => episode?.file_path && void copyPath(episode.file_path)}
              >
                <Copy size={15} aria-hidden="true" />
              </button>
            </div>
          {/if}

          <div class="epd-specs">
            {#if (episode.size_bytes ?? file?.size_bytes ?? 0) > 0}
              <Badge variant="default" size="xs">
                {formatDiskSize(episode.size_bytes ?? file?.size_bytes ?? 0)}
              </Badge>
            {/if}
            {#if file?.placed_kind}
              <Tag label={formatPlacedKind(file.placed_kind)} variant="format" size="xs" />
            {/if}
            {#if file?.release_group}
              <Badge variant="default" size="xs">Group: {file.release_group}</Badge>
            {/if}
            {#if file?.imported_at}
              <span class="epd-spec-muted">Imported {formatImportedDate(file.imported_at)}</span>
            {/if}
          </div>

          {#if file?.original_release}
            <div class="epd-kv">
              <span class="epd-k">Original release</span>
              <span class="epd-v">{file.original_release}</span>
            </div>
          {/if}

          {#if file?.needs_rename && file.expected_relative_path}
            <div class="epd-rename">
              <FilePenLine size={14} aria-hidden="true" />
              <span>Rename to: <code>{file.expected_relative_path}</code></span>
            </div>
          {/if}

          <div class="epd-tracks">
            <MediaTracksBadges
              fileId={epFileId}
              hasFile={true}
              dubbingPath={episode.file_path ?? null}
            />
          </div>
        </section>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="epd-footer">
      <div class="epd-footer-left">
        {#if episode?.has_file && epFileId}
          <Button
            variant="ghost"
            size="sm"
            accent="var(--cui-danger)"
            onclick={onDeleteFile}
          >
            <Trash2 size={14} aria-hidden="true" />
            Delete File
          </Button>
        {/if}
      </div>
      <div class="epd-footer-right">
        <Button variant="secondary" size="sm" onclick={onSmartSearch}>
          <Search size={14} aria-hidden="true" />
          Smart Search
        </Button>
        <Button variant="primary" size="sm" onclick={onLocalization}>
          <Languages size={14} aria-hidden="true" />
          Localization
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .epd-head {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .epd-title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .epd-meta-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .epd-date {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .epd-head-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .epd-mon-btn.is-on {
    color: var(--cui-primary);
  }
  .epd-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .epd-overview {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    color: var(--cui-text-secondary);
  }
  .epd-readiness {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: var(--cui-space-sm);
  }
  .epd-tile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }
  .epd-tile-label {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .epd-tile-value {
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .epd-tile-value.is-ok {
    color: var(--cui-success);
  }
  .epd-tile-value.is-warn {
    color: var(--cui-warning);
  }
  .epd-tile-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
  }
  .epd-dub-slot {
    min-height: 22px;
    display: flex;
    align-items: center;
  }
  .epd-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
  }
  .epd-section-title {
    margin: 0;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
  }
  .epd-path-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }
  .epd-path {
    flex: 1;
    min-width: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .epd-specs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .epd-spec-muted {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .epd-kv {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: var(--cui-text-xs);
  }
  .epd-k {
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }
  .epd-v {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    overflow-wrap: anywhere;
  }
  .epd-rename {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    color: var(--cui-warning);
  }
  .epd-tracks {
    padding-top: 4px;
  }
  .epd-footer {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .epd-footer-left,
  .epd-footer-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
</style>
