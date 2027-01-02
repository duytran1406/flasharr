<script lang="ts">
  import { ArrowRight, ChevronLeft, ChevronRight, History } from 'lucide-svelte';
  import { prefersReducedMotion } from 'svelte/motion';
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
  import MediaCard from '../media/LibraryMediaCard.svelte';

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

  function parseRecordTimestamp(record: Record<string, unknown>): number {
    const raw = record.created_at ?? record.date;
    if (typeof raw === 'number' && Number.isFinite(raw)) {
      return raw < 1e12 ? raw * 1000 : raw;
    }
    if (typeof raw === 'string' && raw.trim() !== '') {
      const asNum = Number(raw);
      if (Number.isFinite(asNum)) return asNum < 1e12 ? asNum * 1000 : asNum;
      const parsed = Date.parse(raw);
      if (!Number.isNaN(parsed)) return parsed;
    }
    return 0;
  }

  function scrollShelf(dir: -1 | 1) {
    if (!scrollerEl) return;
    const [first, second] = scrollerEl.children as HTMLCollectionOf<HTMLElement>;
    if (!second) return;
    const step = second.offsetLeft - first.offsetLeft;
    scrollerEl.scrollBy({
      left: dir * step * 2,
      behavior: prefersReducedMotion.current ? 'instant' : 'smooth',
    });
  }

  $effect(() => {
    const readyMovies = prefetchedMovies;
    const readySeries = prefetchedSeries;
    if (enabled) {
      let current = true;
      untrack(async () => {
        try {
          const [history, series, movies] = await Promise.all([
            fetchHistory(100),
            readySeries ? Promise.resolve(readySeries) : fetchAllSeries(),
            readyMovies ? Promise.resolve(readyMovies) : fetchAllMovies(),
          ]);

          if (!current) return;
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
            .sort((a, b) => parseRecordTimestamp(b) - parseRecordTimestamp(a));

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
                  (record.seriesId != null && entry.id === record.seriesId) ||
                  (title !== '' && entry.title.trim().toLowerCase() === title),
              );
              if (s) item = { id: `tv-${s.id}`, raw: s, type: 'series' };
            } else {
              const m = movies.find(
                (entry: RadarrMovie) =>
                  (record.movieId != null && entry.id === record.movieId) ||
                  (title !== '' && entry.title.trim().toLowerCase() === title),
              );
              if (m) item = { id: `movie-${m.id}`, raw: m, type: 'movie' };
            }

            if (item && !seenIds.has(item.id)) {
              seenIds.add(item.id);
              mapped.push(item);
            }
            if (mapped.length >= 12) break;
          }

          if (mapped.length === 0 && (series.length > 0 || movies.length > 0)) {
            const newestMovies = [...movies].sort((a, b) => (b.id ?? 0) - (a.id ?? 0));
            const newestSeries = [...series].sort((a, b) => (b.id ?? 0) - (a.id ?? 0));
            const fallback: RecentItem[] = [];
            const maxLen = Math.max(newestMovies.length, newestSeries.length);
            for (let i = 0; i < maxLen && fallback.length < 12; i += 1) {
              const m = newestMovies[i];
              if (m) fallback.push({ id: `movie-${m.id}`, raw: m, type: 'movie' });
              const s = newestSeries[i];
              if (s && fallback.length < 12) {
                fallback.push({ id: `tv-${s.id}`, raw: s, type: 'series' });
              }
            }
            items = fallback;
          } else {
            items = mapped;
          }
        } catch (e: unknown) {
          if (current) console.error('Failed to load Recently Added:', e);
        } finally {
          if (current) loading = false;
        }
      });
      return () => {
        current = false;
      };
    } else {
      loading = false;
    }
  });
</script>

<section class="recently-added bento-card" aria-label="Recently added media">
  <div class="bento-head">
    <History size={16} aria-hidden="true" />
    <h2 class="panel-title">Recently Added</h2>
    <div class="shelf-actions">
      {#if items.length > 4}
        <div class="shelf-arrows">
          <button
            type="button"
            class="cui-icon-button"
            aria-label="Scroll recently added left"
            onclick={() => scrollShelf(-1)}
          >
            <ChevronLeft size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            class="cui-icon-button"
            aria-label="Scroll recently added right"
            onclick={() => scrollShelf(1)}
          >
            <ChevronRight size={16} aria-hidden="true" />
          </button>
        </div>
      {/if}
      <a href={resolve('/library')} class="cui-icon-button" aria-label="Open library">
        <ArrowRight size={18} aria-hidden="true" />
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
        <MediaCard item={raw} {type} viewMode="grid" showMediaType={false} />
      {/each}
    </div>
  {:else}
    <div class="shelf-empty">
      <div class="shelf-empty-copy">
        <strong>Your library shelf is empty</strong>
        <span>Movies and episodes appear here after import.</span>
      </div>
      <a href={resolve('/discover')} class="cui-button" data-variant="ghost"
        >Discover <ArrowRight size={16} aria-hidden="true" /></a
      >
    </div>
  {/if}
</section>

<style>
  .recently-added {
    --recent-card-width: clamp(112px, 14.5dvh, 144px);
    display: flex;
    flex-direction: column;
    flex: none;
    min-height: 0;
  }

  .panel-title {
    flex: 1;
  }

  .shelf-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .shelf-arrows {
    display: flex;
    gap: var(--cui-space-xxs);
  }

  .scroller {
    display: flex;
    gap: var(--cui-space-sm);
    overflow-x: auto;
    overflow-y: visible;
    overscroll-behavior-x: contain;
    scroll-behavior: smooth;
    scroll-snap-type: x proximity;
    scroll-padding-inline: var(--cui-space-md);
    padding: var(--cui-space-xs) var(--cui-space-md) var(--cui-space-sm);
    scrollbar-width: none;
  }

  .scroller::-webkit-scrollbar {
    display: none;
  }

  .scroller > :global(*) {
    flex: 0 0 var(--recent-card-width);
    width: var(--recent-card-width);
    scroll-snap-align: start;
  }

  .scroller :global(.cui-mc-title) {
    display: block;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .scroller :global(.cui-mc-progress) {
    position: absolute;
    inset: 0 0 auto;
    margin-top: 0;
  }

  .scroller :global(.cui-mc-progress-track) {
    border-radius: 0;
    background: rgb(0 0 0 / 65%);
    box-shadow: 0 1px 2px rgb(0 0 0 / 90%), 0 3px 8px rgb(0 0 0 / 65%);
  }

  .scroller :global(.cui-mc-progress-count) {
    position: absolute;
    inset: 8px 6px auto auto;
    padding: 3px 5px;
    border-radius: var(--cui-radius-sm);
    background: rgb(0 0 0 / 75%);
    text-shadow: 0 1px 2px #000, 0 0 4px #000;
    box-shadow: 0 2px 6px rgb(0 0 0 / 65%);
  }

  .scroller :global(.cui-media-card:has(.cui-mc-progress) .cui-status-strip) {
    display: none;
  }

  .shelf-skeleton-row {
    display: flex;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-md) var(--cui-space-sm);
    overflow: hidden;
  }

  .poster-skeleton {
    flex: 0 0 var(--recent-card-width);
    width: var(--recent-card-width);
    aspect-ratio: 2 / 3;
    border-radius: var(--cui-radius-card);
    background: linear-gradient(
      100deg,
      var(--cui-surface-2) 40%,
      var(--cui-surface-3) 50%,
      var(--cui-surface-2) 60%
    );
    background-size: 200% 100%;
    animation: shelf-shimmer 1.4s linear infinite;
  }

  @media (max-width: 768px) {
    .recently-added {
      --recent-card-width: 108px;
    }
    .scroller,
    .shelf-skeleton-row {
      padding: var(--cui-space-xs) var(--cui-space-sm) var(--cui-space-sm);
    }
  }

  @keyframes shelf-shimmer {
    to {
      background-position: -200% 0;
    }
  }

  .shelf-empty {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-lg);
    padding: var(--cui-space-xl) var(--cui-space-md);
    flex-wrap: wrap;
  }

  .shelf-empty-copy {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .shelf-empty-copy strong {
    color: var(--cui-text-primary);
  }

  @media (prefers-reduced-motion: reduce) {
    .poster-skeleton {
      animation: none;
    }
    .scroller {
      scroll-behavior: auto;
    }
  }
</style>
