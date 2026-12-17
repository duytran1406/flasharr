<script lang="ts">
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { animeFade } from '$lib/animations';
  import {
    fetchHistory,
    fetchAllSeries,
    fetchAllMovies,
    type SonarrSeries,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import MediaCard from '../MediaCard.svelte';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    enabled?: boolean;
  }

  let { enabled = true }: Props = $props();

  interface RecentItem {
    id: string; // unique key
    raw: SonarrSeries | RadarrMovie;
    type: 'movie' | 'series';
  }

  let items = $state<RecentItem[]>([]);
  let loading = $state(true);

  $effect(() => {
    if (enabled) {
      untrack(async () => {
        try {
          const [history, series, movies] = await Promise.all([
            fetchHistory(100), // Fetch last 100 events
            fetchAllSeries(),
            fetchAllMovies(),
          ]);

          const mapped: RecentItem[] = [];
          const seenIds = new SvelteSet<string>();

          // Two history sources merged into one flat list of import events:
          // v2 answers a flat `items[]` (arr.ts already merges both libraries),
          // the legacy shape nested them under `sonarr.records`/`radarr.records`.
          type HistoryRecord = Record<string, unknown>;
          type AnyHistory = {
            items?: HistoryRecord[];
            sonarr?: { records?: HistoryRecord[] };
            radarr?: { records?: HistoryRecord[] };
          };
          const h = history as AnyHistory | null;
          const allRecords: HistoryRecord[] = [
            ...(h?.items ?? []),
            ...(h?.sonarr?.records ?? []),
            ...(h?.radarr?.records ?? []),
          ]
            .filter((r) =>
              /downloadfolderimported|imported/i.test(String(r?.event_type ?? r?.eventType ?? '')),
            )
            .sort(
              (a, b) =>
                new Date(String(b.date ?? b.title ?? 0)).getTime() -
                new Date(String(a.date ?? a.title ?? 0)).getTime(),
            );

          for (const record of allRecords) {
            let item: RecentItem | null = null;
            const title = String(record.title ?? '')
              .trim()
              .toLowerCase();

            // v2 items carry `library`; legacy carried seriesId/movieId.
            const isSeries =
              record.library === 'sonarr' ||
              (record.seriesId !== undefined && record.seriesId !== null);
            const isMovie =
              record.library === 'radarr' ||
              (record.movieId !== undefined && record.movieId !== null);
            if (!isSeries && !isMovie) continue;

            if (isSeries) {
              const s = series.find(
                (s: SonarrSeries) =>
                  (title !== '' && s.title.trim().toLowerCase() === title) ||
                  (record.seriesId != null && s.id === record.seriesId),
              );
              if (s) {
                item = { id: `tv-${s.id}`, raw: s, type: 'series' };
              }
            } else {
              const m = movies.find(
                (m: RadarrMovie) =>
                  (title !== '' && m.title.trim().toLowerCase() === title) ||
                  (record.movieId != null && m.id === record.movieId),
              );
              if (m) {
                item = { id: `movie-${m.id}`, raw: m, type: 'movie' };
              }
            }

            if (item) {
              if (seenIds.has(item.id)) continue;
              seenIds.add(item.id);
              mapped.push(item);
            }
            if (mapped.length >= 12) break;
          }

          // Fallback: if no import history, show newest library items directly
          if (mapped.length === 0 && (series.length > 0 || movies.length > 0)) {
            const fallback: RecentItem[] = [
              ...movies.slice(0, 6).map((m: RadarrMovie) => ({
                id: `movie-${m.id}`,
                raw: m,
                type: 'movie' as const,
              })),
              ...series.slice(0, 6).map((s: SonarrSeries) => ({
                id: `tv-${s.id}`,
                raw: s,
                type: 'series' as const,
              })),
            ];
            items = fallback;
          } else {
            items = mapped;
          }
        } catch (e: unknown) {
          console.error('Failed to load Recently Added:', e);
          const message = e instanceof Error ? e.message : String(e);
          toasts.error(`Recently Added Error: ${message}`);
        } finally {
          loading = false;
        }
      });
    } else {
      loading = false;
    }
  });
</script>

{#if !loading && items.length > 0}
  <div class="recently-added premium-card" in:animeFade>
    <div class="card-header-premium">
      <span class="material-icons">history</span>
      <span class="label-text">RECENTLY ADDED</span>
      <a href={resolve('/library')} class="view-link-premium" aria-label="View full media library">
        <span class="material-icons" aria-hidden="true">arrow_forward</span>
      </a>
    </div>

    <div class="scroller">
      {#each items as { raw, type, id } (id)}
        <MediaCard item={raw} {type} viewMode="grid" />
      {/each}
    </div>
  </div>
{/if}

<style>
  .recently-added {
    width: 100%;
    margin-top: 1.5rem;
    /* Reset premium-card padding for the scroller to bleed to edges */
    padding-left: 0 !important;
    padding-right: 0 !important;
    overflow: visible !important;
  }

  /* Keep header aligned with card content padding */
  :global(.recently-added .card-header-premium) {
    padding-left: 1.25rem !important;
    padding-right: 1.25rem !important;
    margin-bottom: 0.75rem;
  }

  .scroller {
    display: flex;
    gap: 0.875rem;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 0.25rem 1.25rem 0.75rem 1.25rem;
    scroll-behavior: smooth;
    scroll-snap-type: x proximity;
    scrollbar-width: none;
    mask-image: linear-gradient(to right, black 0%, black calc(100% - 28px), transparent 100%);
    -webkit-mask-image: linear-gradient(
      to right,
      black 0%,
      black calc(100% - 28px),
      transparent 100%
    );
  }

  .scroller::-webkit-scrollbar {
    display: none;
  }

  /* Each card slot: fixed width, no overflow needed (title is in scrim) */
  :global(.recently-added .scroller .media-card) {
    flex: 0 0 120px;
    width: 120px;
  }

  :global(.recently-added .scroller .poster-wrap) {
    height: 180px;
    width: 120px;
  }

  @media (max-width: 768px) {
    :global(.recently-added .scroller .media-card),
    :global(.recently-added .scroller .poster-wrap) {
      flex: 0 0 100px;
      width: 100px;
    }
    :global(.recently-added .scroller .poster-wrap) {
      height: 150px;
    }
  }
</style>
