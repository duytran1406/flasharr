<script lang="ts">
  /**
   * Sonarr/Radarr queue (M7-14). No WebSocket topic for arr data — polls
   * every 5s while mounted.
   */
  import { onMount } from 'svelte';
  import admin from '$lib/stores/arr-admin.svelte';
  import QueueRow from '$lib/components/arr/QueueRow.svelte';

  onMount(() => {
    void admin.fetchQueue();
    const timer = setInterval(() => void admin.fetchQueue(), 5000);
    return () => clearInterval(timer);
  });
</script>

<div class="page">
  <header class="page-head">
    <h1>Queue</h1>
    <div class="actions">
      <button onclick={() => admin.sweepQueue()}>Sweep</button>
      <button onclick={() => admin.fetchQueue()}>Refresh</button>
    </div>
  </header>

  {#if admin.error}
    <p class="error">{admin.error}</p>
  {/if}

  {#if admin.queue.length === 0}
    <p class="empty">{admin.loading ? 'Loading…' : 'Queue is empty.'}</p>
  {:else}
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Title</th>
            <th>Library</th>
            <th>Status</th>
            <th>Progress</th>
            <th>ETA</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each admin.queue as item (`${item.library}:${item.id}`)}
            <QueueRow
              {item}
              onRemove={(id) => admin.removeQueueItem(id)}
              onGrab={(id) => admin.grabQueueItem(id)}
            />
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
