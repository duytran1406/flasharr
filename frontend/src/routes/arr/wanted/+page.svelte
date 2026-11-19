<script lang="ts">
  import { onMount } from 'svelte';
  import admin from '$lib/stores/arr-admin.svelte';
  import WantedRow from '$lib/components/arr/WantedRow.svelte';

  let tab = $state<'missing' | 'cutoff'>('missing');

  const rows = $derived(tab === 'missing' ? admin.wantedMissing : admin.wantedCutoff);

  onMount(() => {
    void admin.fetchWantedMissing();
  });

  function selectTab(next: 'missing' | 'cutoff'): void {
    tab = next;
    if (next === 'cutoff' && admin.wantedCutoff.length === 0) void admin.fetchWantedCutoff();
  }

  function refresh(): void {
    if (tab === 'missing') void admin.fetchWantedMissing();
    else void admin.fetchWantedCutoff();
  }
</script>

<div class="page">
  <header class="page-head">
    <h1>Wanted</h1>
    <div class="actions">
      <button onclick={() => admin.searchWanted(tab === 'cutoff')}>Search all</button>
      <button onclick={refresh}>Refresh</button>
    </div>
  </header>

  <div class="tabs" role="tablist">
    <button class:active={tab === 'missing'} role="tab" aria-selected={tab === 'missing'} onclick={() => selectTab('missing')}>
      Missing
    </button>
    <button class:active={tab === 'cutoff'} role="tab" aria-selected={tab === 'cutoff'} onclick={() => selectTab('cutoff')}>
      Cutoff Unmet
    </button>
  </div>

  {#if admin.error}
    <p class="error">{admin.error}</p>
  {/if}

  {#if rows.length === 0}
    <p class="empty">{admin.loading ? 'Loading…' : 'Nothing wanted here.'}</p>
  {:else}
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Title</th>
            <th>Year</th>
            <th>Library</th>
            <th>Monitored</th>
            <th>Has file</th>
          </tr>
        </thead>
        <tbody>
          {#each rows as item (`${item.library}:${item.id}`)}
            <WantedRow {item} />
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1.5rem;
  }
  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  h1 {
    margin: 0;
    font-size: 1.4rem;
    color: var(--cui-text-primary);
  }
  .actions {
    display: flex;
    gap: 0.5rem;
  }
  .tabs {
    display: flex;
    gap: 0.4rem;
  }
  .tabs button.active {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .table-wrap {
    overflow-x: auto;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass-heavy);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.85rem;
  }
  th,
  :global(td) {
    padding: 0.6rem 0.75rem;
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    color: var(--cui-text-primary);
  }
  th {
    color: var(--cui-text-secondary);
    font-weight: 500;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .empty,
  .error {
    color: var(--cui-text-secondary);
  }
  .error {
    color: var(--cui-danger);
  }
  button {
    min-height: var(--cui-touch-min);
    padding: 0.3rem 0.7rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
    font: inherit;
  }
</style>
