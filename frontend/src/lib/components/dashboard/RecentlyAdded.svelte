<script lang="ts">
  import { ArrowRight, ChevronLeft, ChevronRight, History } from 'lucide-svelte';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import {
    fetchHistory,
    fetchAllSeries,
    fetchAllMovies,
    type SonarrSeries,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import MediaCard from '../MediaCard.svelte';

  interface Props {
    enabled?: boolean;
    prefetchedMovies?: RadarrMovie[] | null;
    prefetchedSeries?: SonarrSeries[] | null;
  }

  let { enabled = true, prefetchedMovies = null, prefetchedSeries = null }: Props = $props();

  interface RecentItem {
    id: string;
    raw: SonarrSeries | RadarrMovie;
    type: 'movie' | 'series';
  }

  let items = $state<RecentItem[]>([]);
  let loading = $state(true);
  let scrollerEl = $state<HTMLDivElement | undefined>();

  function scrollShelf(dir: -1 | 1) {
    if (!scrollerEl) return;
    const step = Math.max(240, Math.round(scrollerEl.clientWidth * 0.65));
    scrollerEl.scrollBy({ left: dir * step });
  }

  $effect(() => {
    const readyMovies = prefetchedMovies;
    const readySeries = prefetchedSeries;
    if (enabled) {
      untrack(async () => {
        try {
          const [history, series, movies] = await Promise.all([
            fetchHistory(100),
            readySeries ? Promise.resolve(readySeries) : fetchAllSeries(),
            readyMovies ? Promise.resolve(readyMovies) : fetchAllMovies(),
          ]);

          const mapped: RecentItem[] = [];
          const seenIds = new SvelteSet<string>();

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

            const isSeries =
              record.library === 'sonarr' ||
              (record.seriesId !== undefined && record.seriesId !== null);
            const isMovie =
              record.library === 'radarr' ||
              (record.movieId !== undefined && record.movieId !== null);
            if (!isSeries && !isMovie) continue;

            if (isSeries) {
              const s = series.find(
                (entry: SonarrSeries) =>
                  (title !== '' && entry.title.trim().toLowerCase() === title) ||
                  (record.seriesId != null && entry.id === record.seriesId),
              );
              if (s) item = { id: `tv-${s.id}`, raw: s, type: 'series' };
            } else {
              const m = movies.find(
                (entry: RadarrMovie) =>
                  (title !== '' && entry.title.trim().toLowerCase() === title) ||
                  (record.movieId != null && entry.id === record.movieId),
              );
              if (m) item = { id: `movie-${m.id}`, raw: m, type: 'movie' };
            }

            if (item && !seenIds.has(item.id)) {
              seenIds.add(item.id);
              mapped.push(item);
            }
            if (mapped.length >= 16) break;
          }

          if (mapped.length === 0 && (series.length > 0 || movies.length > 0)) {
            items = [
              ...movies.slice(0, 8).map((m: RadarrMovie) => ({
                id: `movie-${m.id}`,
                raw: m,
                type: 'movie' as const,
              })),
              ...series.slice(0, 8).map((s: SonarrSeries) => ({
                id: `tv-${s.id}`,
                raw: s,
                type: 'series' as const,
              })),
            ];
          } else {
            items = mapped;
          }
        } catch (e: unknown) {
          console.error('Failed to load Recently Added:', e);
        } finally {
          loading = false;
        }
      });
    } else {
      loading = false;
    }
  });
</script>

<div class="recently-added premium-card no-hover-lift">
  <div class="card-header-premium shelf-header">
    <History size={18} aria-hidden="true" />
    <h2 class="label-text">Recently added</h2>
    {#if items.length > 0}
      <span class="header-count-pill">{items.length}</span>
    {/if}

    <div class="shelf-actions">
      {#if items.length > 4}
        <div class="shelf-arrows">
          <button
            type="button"
            class="shelf-arrow"
            aria-label="Scroll recently added left"
            onclick={() => scrollShelf(-1)}
          >
            <ChevronLeft size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            class="shelf-arrow"
            aria-label="Scroll recently added right"
            onclick={() => scrollShelf(1)}
          >
            <ChevronRight size={16} aria-hidden="true" />
          </button>
        </div>
      {/if}
      <a href={resolve('/library')} class="view-link-premium" aria-label="Library: view all media">
        Library <ArrowRight size={16} aria-hidden="true" />
      </a>
    </div>
  </div>

  {#if loading}
    <div class="shelf-skeleton-row" aria-hidden="true">
      {#each [1, 2, 3, 4, 5, 6, 7] as slot (slot)}
        <div class="poster-skeleton"></div>
      {/each}
    </div>
  {:else if items.length > 0}
    <div class="scroller" bind:this={scrollerEl}>
      {#each items as { raw, type, id } (id)}
        <MediaCard item={raw} {type} viewMode="grid" disableTopStatusBar />
      {/each}
    </div>
  {:else}
    <div class="shelf-empty">
      <div class="shelf-empty-copy">
        <strong>Your library shelf is empty</strong>
        <span>Imported movies and episodes appear here automatically as downloads finish.</span>
      </div>
      <a href={resolve('/discover')} class="shelf-cta"
        >Discover <ArrowRight size={16} aria-hidden="true" /></a
      >
    </div>
  {/if}
</div>

<style>
  .recently-added {
    width: 100%;
    height: 100%;
    min-height: 0;
    margin: 0 !important;
    padding: 0.72rem 0 0.72rem !important;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    overflow: hidden !important;
  }

  .shelf-header {
    padding: 0 1rem !important;
  }

  .shelf-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .shelf-arrows {
    display: flex;
    align-items: center;
    gap: 3px;
  }

  .shelf-arrow {
    width: 32px;
    height: 32px;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 50%, transparent);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.85rem;
    line-height: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .shelf-arrow:hover {
      background: var(--cui-surface-hover);
      border-color: var(--cui-glass-border-active);
      color: var(--cui-primary);
    }
  }

  .scroller {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: stretch;
    gap: 0.75rem;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 0.25rem 1rem 0.1rem;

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

  /* Fluid height-driven 2:3 posters: fill the remaining row height cleanly without ever causing vertical page scroll */
  :global(.recently-added .scroller .media-card),
  :global(.recently-added .scroller .media-card:focus-visible) {
    flex: 0 0 auto;
    height: 100%;
    min-height: 104px;
    aspect-ratio: 2 / 3;
    width: auto;
  }

  :global(.recently-added .scroller .poster-wrap) {
    height: 100%;
    width: 100%;
    aspect-ratio: 2 / 3;
  }

  .shelf-skeleton-row {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: stretch;
    gap: 0.75rem;
    padding: 0.25rem 1rem 0.1rem;
    overflow: hidden;
  }

  .poster-skeleton {
    height: 100%;
    min-height: 104px;
    aspect-ratio: 2 / 3;
    border-radius: var(--cui-radius-surface, 10px);
    background: color-mix(in srgb, var(--cui-surface-0) 55%, transparent);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .shelf-empty {
    position: relative;
    z-index: 1;
    margin: auto 1rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .shelf-empty-copy {
    display: flex;
    flex-direction: column;
    gap: 0.18rem;
    min-width: 0;
  }

  .shelf-empty-copy strong {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .shelf-empty-copy span {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.35;
  }

  .shelf-cta {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    flex-shrink: 0;
    padding: 0.36rem 0.72rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-decoration: none;
    white-space: nowrap;
  }

  @media (hover: hover) and (prefers-reduced-motion: no-preference) {
    .scroller {
      scroll-behavior: smooth;
    }
  }
  @media (pointer: coarse), (max-width: 768px) {
    .shelf-arrow {
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
    }
    .shelf-cta {
      min-height: var(--cui-touch-min);
    }
  }
  @media (max-width: 1024px) {
    .recently-added {
      height: auto;
      min-height: 215px;
    }
    .scroller {
      flex: none;
    }
    .shelf-empty {
      flex-wrap: wrap;
    }

    :global(.recently-added .scroller .media-card),
    :global(.recently-added .scroller .poster-wrap) {
      height: 162px;
      width: 108px;
    }
  }
</style>
