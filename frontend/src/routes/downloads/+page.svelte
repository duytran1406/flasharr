<script lang="ts">
  /**
   * Downloads on the acquisitions API (task M2-8).
   *
   * The store loads one page and everything else arrives as events; this page
   * renders it. Search, status and origin filters go to the server; paging uses
   * the cursor. No timer, no focus handler, no visibility handler (B-RT-09).
   */
  import { onMount } from 'svelte';
  import { toasts } from '$lib/stores/toasts';
  import { acquisitions } from '$lib/stores/acquisitions.svelte';
  import type { AcquisitionAction } from '$lib/stores/acquisitions.svelte';
  import DownloadAddForm from '$lib/components/downloads/DownloadAddForm.svelte';
  import DownloadList from '$lib/components/downloads/DownloadList.svelte';
  import { rowOf, rowsOf, formatEta } from '$lib/components/downloads/view-model';

  const STATE_FILTERS: ReadonlyArray<{ value: string; label: string }> = [
    { value: '', label: 'All' },
    { value: 'downloading', label: 'Downloading' },
    { value: 'queued,resolving,waiting', label: 'Waiting' },
    { value: 'paused', label: 'Paused' },
    { value: 'completed', label: 'Completed' },
    { value: 'failed,cancelled', label: 'Failed' },
  ];
  const ORIGIN_FILTERS: ReadonlyArray<{ value: string; label: string }> = [
    { value: '', label: 'Anyone' },
    { value: 'ui', label: 'You' },
    { value: 'sonarr', label: 'Sonarr' },
    { value: 'radarr', label: 'Radarr' },
  ];

  let search = $state('');
  let statusFilter = $state('');
  let originFilter = $state('');
  let searchTyping: ReturnType<typeof setTimeout> | undefined;

  const rows = $derived(rowsOf(acquisitions.rows));
  const connectionText = $derived(
    acquisitions.loaded ? (acquisitions.error ? 'Offline' : 'Live') : 'Loading…',
  );

  onMount(() => {
    acquisitions.start();
    void acquisitions.load();
    return () => acquisitions.stop();
  });

  function run(action: AcquisitionAction, id: string): void {
    const row = acquisitions.rows.find((item) => item.id === id);
    void acquisitions
      .act(id, action)
      .then(() => toasts.success(`${row?.title ?? 'Download'} ${label(action)}`))
      .catch((error: unknown) => toasts.error(messageOf(error)));
  }

  function label(action: AcquisitionAction): string {
    const labels: Record<AcquisitionAction, string> = {
      pause: 'paused',
      resume: 'resumed',
      cancel: 'cancelled',
      retry: 'retried',
      remove: 'removed',
    };
    return labels[action];
  }

  function messageOf(error: unknown): string {
    if (error instanceof Error) return error.message;
    return 'That did not work.';
  }

  function onSearchInput(): void {
    clearTimeout(searchTyping);
    searchTyping = setTimeout(applyFilters, 300);
  }

  function applyFilters(): void {
    void acquisitions.setFilters({
      state: statusFilter,
      origin: originFilter,
      q: search.trim(),
    });
  }

  function loadMore(): void {
    void acquisitions.loadMore().catch((error: unknown) => toasts.error(messageOf(error)));
  }

  function add(url: string): void {
    void acquisitions
      .add(url)
      .then((created) => toasts.success(`${created.title} added`))
      .catch((error: unknown) => toasts.error(messageOf(error)));
  }
</script>

<svelte:head>
  <title>Downloads - Flasharr</title>
</svelte:head>

<section class="downloads" aria-labelledby="downloads-heading">
    <header class="header">
      <h1 id="downloads-heading">Downloads</h1>
      <span class="connection" role="status">{connectionText}</span>
      <DownloadAddForm onAdd={add} />
    </header>

    <form class="filters" aria-label="Filter downloads" onsubmit={(event) => { event.preventDefault(); applyFilters(); }}>
      <label class="search">
        <span class="sr-only">Search by title</span>
        <input
          type="search"
          placeholder="Search by title"
          bind:value={search}
          oninput={onSearchInput}
        />
      </label>
      <label>
        <span>Status</span>
        <select bind:value={statusFilter} onchange={applyFilters}>
          {#each STATE_FILTERS as filter (filter.value)}
            <option value={filter.value}>{filter.label}</option>
          {/each}
        </select>
      </label>
      <label>
        <span>From</span>
        <select bind:value={originFilter} onchange={applyFilters}>
          {#each ORIGIN_FILTERS as filter (filter.value)}
            <option value={filter.value}>{filter.label}</option>
          {/each}
        </select>
      </label>
    </form>

    {#if acquisitions.error}
      <div class="error" role="alert">{acquisitions.error}</div>
    {/if}

  <DownloadList
    {rows}
    loading={!acquisitions.loaded}
    more={acquisitions.more}
    onAction={run}
    onLoadMore={loadMore}
  />
</section>

<style>
  .downloads {
    padding: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-height: 100%;
    box-sizing: border-box;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 1.4rem;
    color: var(--cui-text-primary);
  }

  .connection {
    font-size: 0.8rem;
    color: var(--cui-text-secondary);
  }

  .filters {
    display: flex;
    gap: 0.75rem;
    flex-wrap: wrap;
    align-items: flex-end;
  }

  .filters label {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    font-size: 0.75rem;
    color: var(--cui-text-secondary);
  }

  .search {
    flex: 1;
    min-width: 12rem;
  }

  input,
  select {
    padding: 0.45rem 0.6rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
    color: var(--cui-text-primary);
    font-size: 0.85rem;
  }

  .error {
    padding: 0.75rem 1rem;
    border: 1px solid var(--cui-danger);
    border-radius: var(--cui-radius-md);
    background: #ff525214;
    color: var(--cui-danger);
    font-size: 0.8rem;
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

  @media (max-width: 768px) {
    .downloads {
      padding: 1rem 1rem max(1rem, env(safe-area-inset-bottom, 0px));
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .downloads :global(*) {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
