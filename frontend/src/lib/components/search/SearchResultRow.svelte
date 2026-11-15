<script lang="ts">
  import type { ResultRow } from '$lib/stores/search.reducer';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import type { GrabPath } from '$lib/stores/search.paths';
  import { byteStyles, formatBytes } from '$lib/utils/format';
  let {
    row,
    target,
    choosePath,
    grabbed,
    busy,
    onGrab,
  }: {
    row: ResultRow;
    target: TargetDto;
    choosePath: boolean;
    grabbed: 'sent' | 'duplicate' | 'error' | undefined;
    busy: boolean;
    onGrab: (candidate: string, path?: GrabPath) => void;
  } = $props();
  let expanded = $state(false);
  let path = $state<GrabPath>('cached');
  const uid = $props.id();
  const candidate = $derived(row.candidates[0]);
  const coverage = $derived.by(() => {
    const c = row.coverage;
    if (c.kind === 'season_pack')
      return target.kind === 'episode' && target.season === c.season
        ? `SEASON PACK · covers S${String(target.season).padStart(2, '0')}E${String(target.episode).padStart(2, '0')}`
        : `SEASON PACK · S${String(c.season).padStart(2, '0')}`;
    if (c.kind === 'multi_season') return `Season packs · ${c.seasons.join(', ')}`;
    if (c.kind === 'episodes')
      return `S${String(c.season).padStart(2, '0')} · ${c.episodes.map((e) => `E${String(e).padStart(2, '0')}`).join(', ')}`;
    return '';
  });
</script>

<article class:new={row.new} aria-label={row.name}>
  <strong>{row.name}</strong>
  <div class="signals">
    <span>Quality score {row.quality}</span>
    {#if row.size_bytes !== null}<span>{formatBytes(row.size_bytes, byteStyles.results)}</span>{/if}
    {#if row.seeders !== null}<span>{row.seeders} seeders</span>{/if}
    {#if coverage}<span>{coverage}</span>{/if}
  </div>
  <div class="offers">
    {#each [...new Set(row.sources)] as source (source)}<span class="chip">{source}</span>{/each}
    {#if row.cache.kind === 'cached'}<span class="chip cached">{row.cache.provider} · cached</span
      >{/if}
  </div>
  <div class="actions">
    <button onclick={() => (expanded = !expanded)} aria-expanded={expanded}
      >{expanded ? 'Hide' : 'Details'}</button
    >
    {#if grabbed === 'sent' || grabbed === 'duplicate'}
      <span role="status" class="cached"
        >{grabbed === 'sent' ? 'Sent to downloads' : 'Already downloading'}</span
      >
    {:else}
      {#if choosePath}
        <fieldset class="path">
          <legend>Download path</legend>
          <label
            ><input type="radio" name="path-{uid}" value="cached" bind:group={path} /> Cached torrent</label
          >
          <label
            ><input type="radio" name="path-{uid}" value="torrent_client" bind:group={path} /> Torrent
            client</label
          >
        </fieldset>
      {/if}
      {#if grabbed === 'error'}<span role="alert">Grab failed.</span>{/if}
      <button
        class="get"
        disabled={busy || !candidate}
        aria-busy={busy}
        onclick={() => candidate && onGrab(candidate, choosePath ? path : undefined)}
        >{busy ? 'Sending…' : grabbed === 'error' ? 'Retry' : 'Get'}</button
      >
    {/if}
  </div>
  {#if expanded}
    <div class="details">
      <p>Group summary · Sources: {row.sources.join(', ')}</p>
      <p>
        Cache: {row.cache.kind === 'cached'
          ? `${row.cache.provider} · cached`
          : row.cache.kind.replaceAll('_', ' ')}
      </p>
      {#if coverage}<p>{coverage}</p>{/if}
      <p>Per-source offer details, indexer, language and HDR tokens not supplied.</p>
    </div>
  {/if}
</article>

<style>
  article {
    padding: 12px;
    border-bottom: 1px solid var(--cui-glass-border);
    border-left: 3px solid transparent;
    background: var(--cui-glass);
  }
  article.new {
    border-left-color: var(--cui-primary);
  }
  strong {
    display: block;
    overflow-wrap: anywhere;
    color: var(--cui-text-primary);
    font-size: 14px;
  }
  .signals,
  .offers,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
    align-items: center;
  }
  .signals,
  .chip {
    font: 12px var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }
  .chip {
    padding: 4px 6px;
    border: 1px solid var(--cui-glass-border);
  }
  .cached {
    color: var(--cui-success);
  }
  .path {
    display: flex;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: 0;
    font-size: 12px;
    color: var(--cui-text-secondary);
  }
  .path legend {
    padding: 0;
  }
  .path label {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    min-height: 36px;
  }
  .actions {
    justify-content: flex-end;
  }
  button {
    min-height: 36px;
    padding: 6px 12px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .get {
    color: var(--cui-surface-0);
    background: var(--cui-primary);
  }
  .details {
    color: var(--cui-text-secondary);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  @media (max-width: 540px) {
    .get {
      width: 100%;
      min-height: 44px;
    }
    .actions {
      width: 100%;
    }
  }
</style>
