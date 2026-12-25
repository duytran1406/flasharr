<script lang="ts">
  import { Check, Clock, Radio, TriangleAlert } from 'lucide-svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';

  interface Props {
    sources?: SourceRow[];
    done?: boolean;
    compact?: boolean;
    onCancel?: () => void;
  }

  let { sources = [], done = false, compact = false, onCancel }: Props = $props();

  const answered = $derived(sources.filter((source) => source.state !== 'searching').length);
  const total = $derived(sources.length);
  const title = $derived(
    done
      ? 'Search complete'
      : total === 0
        ? 'Connecting to sources'
        : answered < total
          ? 'Scanning sources'
          : 'Finishing search',
  );
</script>

<section class="search-progress" class:compact aria-label="Search progress">
  <div class="progress-heading">
    <div class="progress-message" role="status" aria-atomic="true">
      <h3><Radio size={18} aria-hidden="true" color="var(--cui-primary)" />{title}</h3>
      <p>
        {#if total > 0}
          <strong>{answered} / {total}</strong> sources responded
        {:else}
          Waiting for sources to connect
        {/if}
      </p>
    </div>
    {#if onCancel}
      <button type="button" onclick={onCancel}>Cancel search</button>
    {/if}
  </div>

  <div
    class="response-track"
    role="progressbar"
    aria-label="Source responses"
    aria-valuemin="0"
    aria-valuemax={total || undefined}
    aria-valuenow={total ? answered : undefined}
    aria-valuetext={total ? `${answered} of ${total} sources responded` : 'Connecting to sources'}
  >
    <span
      class:connecting={total === 0}
      style:width={total ? `${(answered / total) * 100}%` : '12%'}
    ></span>
  </div>

  {#if sources.length > 0}
    {#if !compact}
      <div class="source-labels" aria-hidden="true">
        <span>Source</span><span>Status</span><span>Releases</span>
      </div>
    {/if}
    <ul class="source-list" aria-label="Live source status">
      {#each sources as source (source.source)}
        <li class:failed={source.state === 'failed' || source.state === 'timed_out'}>
          <span class="source-name">{source.label}</span>
          <span class="source-state" class:active={source.state === 'searching'}>
            <span class="state-mark" aria-hidden="true">
              {#if source.state === 'done'}<Check
                  size={16}
                />{:else if source.state === 'searching'}<Clock size={16} />{:else}<TriangleAlert
                  size={16}
                />{/if}
            </span>
            {source.state === 'done'
              ? 'Complete'
              : source.state === 'failed'
                ? 'Unavailable'
                : source.state === 'timed_out'
                  ? 'Timed out'
                  : 'Searching'}
          </span>
          <span
            class="source-count"
            aria-label={source.state === 'done' ? `${source.count ?? 0} releases` : 'No count yet'}
          >
            {source.state === 'done' ? (source.count ?? 0).toLocaleString() : '—'}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  {#if !compact}
    <p class="progress-note">Results appear as each source responds.</p>
  {/if}
</section>

<style>
  .search-progress {
    width: 100%;
    min-width: 0;
    padding: var(--cui-space-lg) 0;
    color: var(--cui-text-primary);
  }

  .progress-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: var(--cui-space-md);
  }

  .progress-message {
    min-width: 0;
  }

  h3 {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 600;
  }

  p {
    margin: var(--cui-space-xxs) 0 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  strong,
  .source-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  strong {
    margin-right: 0.35rem;
    font-weight: 500;
  }

  button {
    min-height: var(--cui-control-height, 40px);
    padding: 0 var(--cui-space-md);
    flex: 0 0 auto;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control);
    background: transparent;
    color: var(--cui-text-secondary);
    font: inherit;
    font-size: var(--cui-text-sm);
    cursor: pointer;
  }

  button:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
    border-color: var(--cui-text-secondary);
  }

  button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .response-track {
    height: 3px;
    overflow: hidden;
    background: var(--cui-surface-3);
  }

  .response-track > span {
    display: block;
    height: 100%;
    background: var(--cui-primary);
  }

  .connecting {
    opacity: 0.55;
  }

  .source-labels,
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(7rem, 0.4fr) 5rem;
    align-items: baseline;
    gap: 1rem;
  }

  .source-labels {
    padding: var(--cui-space-lg) 0 var(--cui-space-xs);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .source-labels > :last-child {
    text-align: right;
  }

  .source-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: var(--cui-space-sm) 0;
    border-bottom: 1px solid var(--cui-line, var(--cui-glass-border));
    font-size: var(--cui-text-sm);
  }

  .source-name {
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }

  .source-state {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .state-mark {
    display: flex;
    flex: 0 0 auto;
    color: var(--cui-primary);
    text-align: center;
  }

  .active {
    color: var(--cui-primary);
  }

  .failed .source-state,
  .failed .state-mark {
    color: var(--cui-warning);
  }

  .source-count {
    text-align: right;
  }

  .progress-note {
    margin-top: 1.25rem;
    font-size: var(--cui-text-xs);
  }

  .compact {
    padding: 0 0 1.25rem;
  }

  .compact .progress-heading {
    margin-bottom: 0.75rem;
  }

  .compact h3 {
    font-size: var(--cui-text-sm);
    letter-spacing: 0;
  }

  .compact .progress-message {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.5rem 1rem;
  }

  .compact p {
    margin: 0;
    font-size: var(--cui-text-xs);
  }

  .compact .source-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1.5rem;
    margin-top: 0.75rem;
  }

  .compact li {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0;
    border: 0;
    font-size: var(--cui-text-xs);
  }

  @media (prefers-reduced-motion: no-preference) {
    .response-track > span {
      transition: width 220ms ease-out;
    }
  }

  @media (max-width: 480px) {
    .progress-heading {
      align-items: flex-start;
      flex-wrap: wrap;
    }

    .source-labels,
    li {
      grid-template-columns: minmax(0, 1fr) 6.5rem 3.5rem;
      gap: 0.5rem;
    }
  }

  @media (forced-colors: active) {
    .response-track {
      border: 1px solid CanvasText;
    }

    .response-track > span {
      background: Highlight;
      forced-color-adjust: none;
    }

    button:focus-visible {
      outline-color: Highlight;
    }
  }
</style>
