<script lang="ts">
  /**
   * Per-source status region (search-results-screen.md section 2).
   * Shows one row per source as it starts, finishes or fails.
   * Bottom line gives the session summary while running and after.
   */
  import type { SearchState, SourceRow } from '$lib/stores/search.reducer';

  interface Props {
    state: SearchState;
  }

  const { state }: Props = $props();

  const doneCount = $derived(
    state.sources.filter((s) => s.state === 'done').length,
  );

  function elapsedLabel(src: SourceRow): string {
    if (src.state !== 'searching') return '';
    const secs = Math.floor((Date.now() - src.startedAt) / 1000);
    const mm = String(Math.floor(secs / 60)).padStart(2, '0');
    const ss = String(secs % 60).padStart(2, '0');
    return ` ${mm}:${ss}`;
  }
</script>

<div class="sources">
  {#each state.sources as src (src.source)}
    <div class="source-row" class:searching={src.state === 'searching'}>
      <span
        class="dot"
        class:dot-cyan={src.state === 'searching'}
        class:dot-green={src.state === 'done'}
        class:dot-red={src.state === 'failed' || src.state === 'timed_out'}
        aria-hidden="true"
      ></span>
      <span class="src-label">{src.label}</span>
      {#if src.state === 'searching'}
        <span class="src-detail" aria-live="polite">{elapsedLabel(src)}</span>
      {:else if src.state === 'done'}
        <span class="src-detail">{src.count ?? 0} results</span>
      {:else if src.state === 'failed'}
        <span class="src-detail src-err">{src.message ?? 'failed'}</span>
      {:else if src.state === 'timed_out'}
        <span class="src-detail src-err">{src.message ?? 'timed out'}</span>
      {/if}
    </div>
  {/each}

  <div class="session-line" role="status" aria-live="polite">
    {#if state.lifecycle === 'finished'}
      Search finished · {state.total} result{state.total !== 1 ? 's' : ''} in {state.rows.length} group{state.rows.length !== 1 ? 's' : ''}
    {:else if state.sources.length}
      Searching… {doneCount} of {state.sources.length} sources answered
    {:else}
      Searching…
    {/if}
  </div>
</div>

<style>
  .sources {
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 10px 0 6px;
  }

  .source-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 0;
    font-size: 12.5px;
    color: var(--cui-fg-2, #94a3b8);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--cui-fg-3, #718096);
  }
  .dot-cyan {
    background: var(--cui-primary, #00f3ff);
    box-shadow: 0 0 6px var(--cui-primary, #00f3ff);
  }
  .dot-green { background: var(--cui-success, #22c55e); }
  .dot-red   { background: var(--cui-danger, #ff5252); }

  @media (prefers-reduced-motion: no-preference) {
    .searching .dot-cyan {
      animation: pulse 1s ease-in-out infinite;
    }
  }
  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.4; }
  }

  .src-label {
    color: var(--cui-fg, #e2e8f0);
    font-weight: 500;
  }
  .src-detail {
    color: var(--cui-fg-3, #718096);
    font-variant-numeric: tabular-nums;
  }
  .src-err { color: var(--cui-danger, #ff5252); }

  .session-line {
    margin-top: 6px;
    padding-top: 6px;
    border-top: 1px solid var(--cui-line, rgba(255,255,255,0.08));
    font-size: 12px;
    color: var(--cui-fg-3, #718096);
  }
</style>
