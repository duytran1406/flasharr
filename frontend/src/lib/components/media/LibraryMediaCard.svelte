<script lang="ts">
  import { Film, Tv } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { MediaCard, ProgressBar } from '@media-set/core-ui';
  import {
    getSeriesPoster,
    getMoviePoster,
    formatDiskSize,
    type SonarrSeries,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { mediaCardStatus, type CardLibraryState } from '$lib/utils/mediaCardStatus';

  type LibraryCardItem = (SonarrSeries | RadarrMovie) & {
    tmdb_id?: number;
    cardState?: CardLibraryState;
    runtime?: number;
    sizeOnDisk?: number;
    hasFile?: boolean;
    statistics?: {
      episodeCount?: number;
      episodeFileCount?: number;
      seasonCount?: number;
      sizeOnDisk?: number;
    };
  };

  interface Props {
    item: LibraryCardItem;
    type: 'series' | 'movie';
    viewMode?: 'grid' | 'list';
    showMediaType?: boolean;
  }

  let { item, type, viewMode = 'grid', showMediaType = true }: Props = $props();

  const isSeries = $derived(type === 'series');
  const libraryState = $derived({
    tvdbId: 'tvdbId' in item ? item.tvdbId : undefined,
    monitored: item.monitored,
    hasFile: item.hasFile,
    status: item.status,
    episodeCount: item.statistics?.episodeCount,
    episodeFileCount: item.statistics?.episodeFileCount,
    ...item.cardState,
  });

  const status = $derived(
    mediaCardStatus({
      kind: type,
      library: libraryState,
      transfer: downloadStore.transferFor({
        kind: type,
        tmdbId: item.tmdbId ?? item.tmdb_id,
        tvdbId: 'tvdbId' in item ? item.tvdbId : undefined,
      }),
    }),
  );

  const epCount = $derived(status.total ?? 0);
  const epFileCount = $derived(status.owned ?? 0);
  const missing = $derived(
    isSeries && status.total !== null && status.owned !== null
      ? Math.max(0, epCount - epFileCount)
      : 0,
  );
  const progress = $derived(status.progress);
  const posterUrl = $derived(
    isSeries ? getSeriesPoster(item as SonarrSeries) : getMoviePoster(item as RadarrMovie),
  );
  const cardHref = $derived(
    isSeries
      ? resolve('/library/series/[id]', { id: String(item.id) })
      : resolve('/library/movie/[id]', { id: String(item.id) }),
  );
  const metadata = $derived(
    [
      isSeries && item.statistics?.seasonCount ? `${item.statistics.seasonCount}S` : null,
      !isSeries && item.runtime ? `${item.runtime}m` : null,
      formatDiskSize(isSeries ? item.statistics?.sizeOnDisk || 0 : item.sizeOnDisk || 0),
    ]
      .filter(Boolean)
      .join(' · '),
  );
  const coverageLabel = $derived(status.verified ? 'released episodes' : 'catalog episodes');
  const coverage = $derived(
    isSeries && status.total !== null && status.owned !== null
      ? { owned: epFileCount, total: epCount, label: coverageLabel, percent: progress }
      : undefined,
  );
</script>

<MediaCard
  title={item.title}
  {posterUrl}
  density={viewMode === 'list' ? 'list' : 'default'}
  href={cardHref}
  status={{ label: status.label, color: status.color }}
  {coverage}
  year={item.year}
  rating={item.rating ?? null}
  mediaType={showMediaType ? (isSeries ? 'tv' : 'movie') : undefined}
  {metadata}
  overview={item.overview ?? ''}
>
  {#snippet placeholder()}
    {#if isSeries}<Tv size={22} aria-hidden="true" />{:else}<Film size={22} aria-hidden="true" />{/if}
  {/snippet}
  {#snippet listExtra()}
    {#if isSeries && progress > 0}
      <div class="lib-prog">
        <ProgressBar label="{item.title} coverage" value={progress} color={status.color} />
      </div>
    {/if}
    {#if missing > 0}
      <span class="lib-missing">{missing} missing</span>
    {/if}
    {#if item.monitored}
      <span class="lib-monitored">Monitored</span>
    {/if}
  {/snippet}
</MediaCard>

<style>
  .lib-prog {
    width: 96px;
    flex: none;
  }
  .lib-missing {
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
    font-weight: 600;
  }
  .lib-monitored {
    font-size: var(--cui-text-xs);
    color: var(--cui-success);
    font-weight: 600;
  }
</style>
