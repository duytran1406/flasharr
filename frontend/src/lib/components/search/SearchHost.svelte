<script lang="ts">
  /**
   * Mounts the search dialog from the global `ui` store (task M3-9b).
   *
   * Every entry point (movie, series, collection pages) calls
   * `ui.openSmartSearch(...)`; this host is the single place that turns that
   * request into the session-based dialog, so the pages do not each carry a
   * copy. When no search is open it renders nothing and owns no state.
   */
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import SearchModal from './SearchModal.svelte';

  const data = $derived(ui.smartSearchData);
  const hasSearch = $derived(capabilities.has('search'));
  const open = $derived(ui.smartSearchModalOpen && data !== null && hasSearch);

  /** The search request derived from what the page asked for. */
  const request = $derived.by((): { media: MediaRefDto; target: TargetDto } | null => {
    const d = data;
    if (!d) return null;
    const tmdbNum = Number(d.tmdbId);
    const tvdbNum = d.tvdbId ? Number(d.tvdbId) : NaN;
    const yearNum = typeof d.year === 'string' ? Number(d.year) : (d.year ?? NaN);
    const media: MediaRefDto = {
      type: d.type === 'movie' ? 'movie' : 'series',
      tmdb: Number.isFinite(tmdbNum) && tmdbNum > 0 ? tmdbNum : null,
      tvdb: Number.isFinite(tvdbNum) && tvdbNum > 0 ? tvdbNum : null,
      imdb: d.imdbId?.trim() || null,
      title: d.title,
      year: Number.isFinite(yearNum) && yearNum > 0 ? yearNum : null,
      collection_id: d.collectionId && d.collectionId > 0 ? d.collectionId : null,
      collection_name: d.collectionName?.trim() || null,
    };
    const target = targetOf(d.type, d.season, d.episode);
    return { media, target };
  });

  /**
   * What part of the media is wanted. A series with an episode searches that
   * episode; a series with a season searches the season; a series with
   * neither searches season 1, the only choice the dialog can express.
   */
  function targetOf(
    type: 'movie' | 'tv',
    season: number | undefined,
    episode: number | undefined,
  ): TargetDto {
    if (type === 'movie') return { kind: 'movie' };
    if (episode !== undefined && season !== undefined) return { kind: 'episode', season, episode };
    return { kind: 'season', season: season ?? 1 };
  }
</script>

{#if open && request}
  <SearchModal
    {open}
    media={request.media}
    target={request.target}
    onClose={() => ui.closeSmartSearch()}
  />
{/if}
