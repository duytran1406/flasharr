<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Plus } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { MediaCard, type BadgeTone, type BadgeVariant } from '@media-set/core-ui';
  import { getBackdropUrl, getPosterUrl } from '$lib/services/tmdb';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { mediaCardStatus, type CardLibraryState } from '$lib/utils/mediaCardStatus';
  import { appendTvTmdbSource } from '$lib/utils/tvRoute';

  interface Props {
    id: number;
    title: string;
    posterPath?: string | null;
    backdropPath?: string | null;
    mode?: 'poster' | 'banner';
    voteAverage?: number;
    releaseDate?: string;
    year?: number;
    overview?: string;
    mediaType?: 'movie' | 'tv';
    badge?: { text: string; tone?: BadgeTone; variant?: BadgeVariant; color?: string };
    libraryState?: CardLibraryState | null;
    href?: string;
    metadata?: string;
    actions?: Snippet;
    onClick?: () => void;
    onQuickAdd?: () => void;
    hideDetailsButton?: boolean;
  }

  let {
    id,
    title,
    posterPath = null,
    backdropPath = null,
    mode = 'poster',
    voteAverage = 0,
    releaseDate = '',
    year,
    overview = '',
    mediaType = 'movie',
    badge,
    libraryState,
    href,
    metadata,
    actions,
    onClick,
    onQuickAdd,
  }: Props = $props();

  const posterUrl = $derived(getPosterUrl(posterPath, 'w342'));
  const backdropUrl = $derived(getBackdropUrl(backdropPath, 'w780'));
  const displayYear = $derived(year ?? (releaseDate ? releaseDate.substring(0, 4) : 'N/A'));

  const cardHref = $derived(
    href ??
      (mediaType === 'tv'
        ? libraryState?.tvdbId && libraryState.tvdbId > 0
          ? resolve('/tv/[id]', { id: String(libraryState.tvdbId) })
          : appendTvTmdbSource(resolve('/tv/[id]', { id: String(id) }))
        : resolve('/movie/[id]', { id: String(id) })),
  );

  const transfer = $derived(
    downloadStore.transferFor({
      kind: mediaType === 'tv' ? 'series' : 'movie',
      tmdbId: id,
      tvdbId: libraryState?.tvdbId,
    }),
  );

  const status = $derived(
    mediaCardStatus({
      kind: mediaType === 'tv' ? 'series' : 'movie',
      library: libraryState,
      releaseDate,
      transfer,
    }),
  );

  const hasStatus = $derived(Boolean(libraryState || transfer));
  const coverageLabel = $derived(status.verified ? 'released episodes' : 'catalog episodes');
  const coverage = $derived(
    mediaType === 'tv' && status.total !== null && status.owned !== null
      ? {
          owned: status.owned,
          total: status.total,
          label: coverageLabel,
          percent: status.progress,
        }
      : undefined,
  );
  const canQuickAdd = $derived(
    Boolean(onQuickAdd && libraryState === null && (!transfer || transfer === 'FAILED')),
  );
</script>

<MediaCard
  {title}
  {posterUrl}
  {backdropUrl}
  aspect={mode}
  href={onClick ? undefined : cardHref}
  onClick={onClick ? () => onClick?.() : undefined}
  status={hasStatus ? { label: status.label, color: status.color } : undefined}
  {coverage}
  year={displayYear}
  rating={voteAverage}
  {mediaType}
  {metadata}
  {overview}
  topBadge={badge}
>
  {#snippet actions()}
    {#if actions}
      {@render actions()}
    {:else if canQuickAdd}
      <button
        type="button"
        class="cui-icon-button quick-add-btn"
        aria-label={`Add ${title} to library`}
        title={`Add ${title} to library`}
        onclick={onQuickAdd}
      >
        <Plus size={16} aria-hidden="true" />
      </button>
    {/if}
  {/snippet}
</MediaCard>

<style>
  .quick-add-btn {
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-border-accent-soft);
    border-radius: var(--cui-control-radius-inner);
    background: color-mix(in srgb, var(--cui-surface-1) 86%, transparent);
    color: var(--cui-primary);
  }
  @media (hover: hover) {
    .quick-add-btn:hover {
      background: var(--cui-primary);
      border-color: var(--cui-primary);
      color: var(--cui-on-primary);
      box-shadow: var(--cui-control-glow);
    }
  }
</style>
