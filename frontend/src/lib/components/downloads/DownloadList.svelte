<script lang="ts">
  /**
   * The downloads list: a table on desktop, cards on a phone, both from the same
   * view-model rows (task M2-8). Row logic lives in `view-model.ts`.
   */
  import type { AcquisitionAction } from '$lib/stores/acquisitions.svelte';
  import type { DownloadRow } from './view-model';

  interface Props {
    rows: DownloadRow[];
    loading: boolean;
    more: boolean;
    onAction: (action: AcquisitionAction, id: string) => void;
    onLoadMore: () => void;
  }

  let { rows, loading, more, onAction, onLoadMore }: Props = $props();

  const ACTION_LABELS: Record<AcquisitionAction, string> = {
    pause: 'Pause',
    resume: 'Resume',
    cancel: 'Cancel',
    retry: 'Retry',
    remove: 'Remove',
  };
</script>

{#if loading}
  <p class="empty" role="status">Loading downloads…</p>
{:else if rows.length === 0}
  <p class="empty">No downloads match this filter. Paste a link above to start one.</p>
{:else}
  <div class="table-wrap">
    <table>
      <thead>
        <tr>
          <th scope="col">Title</th>
          <th scope="col">Status</th>
          <th scope="col">From</th>
          <th scope="col">Progress</th>
          <th scope="col">Speed</th>
          <th scope="col">Size</th>
          <th scope="col">Added</th>
          <th scope="col"><span class="sr-only">Actions</span></th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.id)}
          <tr>
            <td class="title">
              <span>{row.title}</span>
              <span class="source">{row.source}</span>
              {#if row.stepLabel}
                <span class="step-chip">{row.stepLabel}</span>
              {/if}
              {#if row.fallbackNote}
                <span class="fallback-note" role="note">{row.fallbackNote}</span>
              {/if}
              {#if row.error}
                <span class="row-error" role="alert">{row.error}</span>
              {/if}
            </td>
            <td><span class="status {row.status.tone}">{row.status.label}</span></td>
            <td>{row.origin}</td>
            <td>
              {#if row.progress !== null}
                <progress max="100" value={row.progress} aria-label="Progress"></progress>
                <span class="percent">{row.progressLabel}</span>
              {:else}
                <span class="percent">—</span>
              {/if}
            </td>
            <td>{row.speed}</td>
            <td>{row.size}</td>
            <td>{row.addedAt}</td>
            <td class="actions">
              {#each row.actions as action (action)}
                <button
                  type="button"
                  class="action {action}"
                  onclick={() => onAction(action, row.id)}
                >
                  {ACTION_LABELS[action]}
                </button>
              {/each}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <ul class="cards">
    {#each rows as row (row.id)}
      <li class="card">
        <span class="title">{row.title}</span>
        <span class="status {row.status.tone}">{row.status.label}</span>
        <span class="source">{row.origin} · {row.source}</span>
        {#if row.stepLabel}
          <span class="step-chip">{row.stepLabel}</span>
        {/if}
        {#if row.fallbackNote}
          <span class="fallback-note" role="note">{row.fallbackNote}</span>
        {/if}
        {#if row.progress !== null}
          <progress max="100" value={row.progress} aria-label="Progress"></progress>
          <span class="percent">{row.progressLabel} · {row.speed}</span>
        {:else}
          <span class="percent">{row.size}</span>
        {/if}
        {#if row.error}
          <span class="row-error" role="alert">{row.error}</span>
        {/if}
        <span class="actions">
          {#each row.actions as action (action)}
            <button type="button" class="action {action}" onclick={() => onAction(action, row.id)}>
              {ACTION_LABELS[action]}
            </button>
          {/each}
        </span>
      </li>
    {/each}
  </ul>

  {#if more}
    <button type="button" class="more" onclick={onLoadMore}>Load more</button>
  {/if}
{/if}

<style>
  .empty {
    padding: 2rem 1rem;
    text-align: center;
    color: var(--cui-text-secondary);
    font-size: 0.9rem;
  }

  .table-wrap {
    overflow-x: auto;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.82rem;
  }

  th,
  td {
    padding: 0.55rem 0.75rem;
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    color: var(--cui-text-primary);
    vertical-align: top;
  }

  th {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--cui-text-secondary);
    font-weight: 600;
  }

  .title {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 12rem;
  }

  .source,
  .percent {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .status {
    padding: 0.1rem 0.45rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid currentColor;
    font-size: 0.7rem;
    white-space: nowrap;
  }

  .status.active {
    color: var(--cui-primary);
  }

  .status.done {
    color: var(--cui-success);
  }

  .status.waiting {
    color: var(--cui-text-secondary);
  }

  .status.failed {
    color: var(--cui-danger);
  }

  .row-error {
    font-size: 0.72rem;
    color: var(--cui-danger);
  }

  .step-chip {
    align-self: flex-start;
    padding: 0.05rem 0.4rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .fallback-note {
    font-size: 0.72rem;
    color: var(--cui-warning, var(--cui-text-secondary));
    font-style: italic;
  }

  .actions {
    display: flex;
    gap: 0.25rem;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .action {
    padding: 0.2rem 0.5rem;
    font-size: 0.72rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
  }

  .action:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }

  .action.remove {
    color: var(--cui-danger);
  }

  progress {
    width: 6rem;
    height: 0.35rem;
    vertical-align: middle;
  }

  .cards {
    display: none;
    list-style: none;
    margin: 0;
    padding: 0;
    flex-direction: column;
    gap: 0.6rem;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.8rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass);
  }

  .more {
    margin-top: 0.75rem;
    align-self: center;
    padding: 0.4rem 1rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
  }

  @media (max-width: 768px) {
    .table-wrap {
      display: none;
    }

    .cards {
      display: flex;
    }
  }
</style>
