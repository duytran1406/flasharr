<script lang="ts">
  /**
   * The search dialog (search-results-screen.md, replaces SmartSearchModal).
   * Opens a server-side search session, subscribes to `search:<id>`, and
   * closes it when the dialog closes (A-M3-6). Accepts a `media` ref and a
   * `target` (movie, season, series). Filters: All, Fshare, Torrent,
   * Episodes, Packs (section 3).
   */
  import { Modal } from '@media-set/core-ui';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import { search } from '$lib/stores/search.svelte';
  import SearchSourceStatus from './SearchSourceStatus.svelte';
  import SearchResultRow from './SearchResultRow.svelte';
  import type { ResultRow } from '$lib/stores/search.reducer';

  interface Props {
    open: boolean;
    media: MediaRefDto;
    target: TargetDto;
    onClose: () => void;
  }

  const { open, media, target, onClose }: Props = $props();

  let filter = $state<'all' | 'fshare' | 'torrent' | 'episodes' | 'packs'>('all');

  const filterOptions: Array<{ value: typeof filter; label: string }> = [
    { value: 'all', label: 'All' },
    { value: 'fshare', label: 'Fshare' },
    { value: 'torrent', label: 'Torrent' },
    { value: 'episodes', label: 'Episodes' },
    { value: 'packs', label: 'Packs' },
  ];

  /** Filters the result rows per section 3. */
  const filteredRows = $derived.by((): ResultRow[] => {
    const rows = search.state.rows;
    if (filter === 'all') return rows;
    if (filter === 'fshare')
      return rows.filter((r) => r.sources.some((s) => s.toLowerCase() === 'fshare'));
    if (filter === 'torrent')
      return rows.filter((r) => r.sources.some((s) => s.toLowerCase() !== 'fshare'));
    if (filter === 'episodes')
      return rows.filter((r) => r.coverage.kind === 'episodes');
    if (filter === 'packs')
      return rows.filter((r) => r.coverage.kind === 'season_pack' || r.coverage.kind === 'multi_season');
    return rows;
  });

  const title = $derived(titleFor(media, target));

  function titleFor(m: MediaRefDto, t: TargetDto): string {
    if (t.kind === 'movie') return m.title;
    if (t.kind === 'season') return `${m.title} — Season ${t.season}`;
    return m.title;
  }

  $effect(() => {
    if (open && !search.session) {
      void search.start(media, target);
    }
  });

  function handleClose() {
    void search.close();
    onClose();
  }
</script>

<Modal {open} onClose={handleClose} maxWidth="800px" accent="var(--cui-primary, #00f3ff)">
  {#snippet header()}
    <div class="header">
      <h2 class="title">{title}</h2>
      <button type="button" class="close-btn" onclick={handleClose} aria-label="Close">×</button>
    </div>
  {/snippet}

  <div class="body">
    {#if search.error}
      <div class="err-banner" role="alert">{search.error}</div>
    {:else}
      <SearchSourceStatus state={search.state} />

      <div class="filters">
        {#each filterOptions as opt (opt.value)}
          <button
            type="button"
            class="filter-btn"
            class:filter-active={filter === opt.value}
            onclick={() => (filter = opt.value)}
          >
            {opt.label}
          </button>
        {/each}
      </div>

      <div class="results" role="region" aria-live="polite" aria-label="Search results">
        {#if filteredRows.length === 0 && search.state.lifecycle === 'finished'}
          <div class="empty">No results found.</div>
        {:else if filteredRows.length === 0 && search.state.sources.length > 0}
          <div class="empty">Waiting for results…</div>
        {:else}
          {#each filteredRows as row (row.id)}
            <SearchResultRow
              {row}
              grabbed={search.grabbed[row.candidates[0]]}
              busy={search.busy.has(row.candidates[0])}
              onGrab={(c) => search.grab(c)}
            />
          {/each}
        {/if}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="footer">
      <button type="button" class="btn-close" onclick={handleClose}>Close</button>
    </div>
  {/snippet}
</Modal>

<style>
  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px 10px;
  }
  .title {
    font-size: 18px;
    font-weight: 700;
    color: var(--cui-fg, #e2e8f0);
    margin: 0;
  }
  .close-btn {
    width: 30px;
    height: 30px;
    border: none;
    background: transparent;
    color: var(--cui-fg-2, #94a3b8);
    font-size: 28px;
    line-height: 1;
    cursor: pointer;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .close-btn:hover { color: var(--cui-fg, #e2e8f0); }

  .body {
    padding: 0 18px 12px;
    max-height: 70vh;
    overflow-y: auto;
  }

  .err-banner {
    padding: 12px;
    background: rgba(255,82,82,0.14);
    border-left: 3px solid var(--cui-danger, #ff5252);
    color: var(--cui-danger, #ff5252);
    border-radius: 3px;
    font-size: 13px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 10px 0;
    border-bottom: 1px solid var(--cui-line, rgba(255,255,255,0.08));
  }
  .filter-btn {
    padding: 4px 11px;
    border-radius: 14px;
    border: 1px solid var(--cui-line-2, rgba(255,255,255,0.14));
    background: transparent;
    color: var(--cui-fg-2, #94a3b8);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: all 0.12s;
  }
  .filter-active {
    border-color: var(--cui-primary, #00f3ff);
    background: rgba(0,243,255,0.12);
    color: var(--cui-primary, #00f3ff);
  }
  .filter-btn:hover:not(.filter-active) {
    border-color: var(--cui-primary, #00f3ff);
  }

  .results {
    min-height: 200px;
  }
  .empty {
    padding: 40px 20px;
    text-align: center;
    color: var(--cui-fg-3, #718096);
    font-size: 13px;
  }

  .footer {
    padding: 10px 18px 14px;
    border-top: 1px solid var(--cui-line, rgba(255,255,255,0.08));
    display: flex;
    justify-content: flex-end;
  }
  .btn-close {
    padding: 6px 16px;
    border-radius: 4px;
    border: 1px solid var(--cui-line-2, rgba(255,255,255,0.14));
    background: transparent;
    color: var(--cui-fg, #e2e8f0);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .btn-close:hover {
    border-color: var(--cui-primary, #00f3ff);
    background: rgba(0,243,255,0.08);
  }
</style>
