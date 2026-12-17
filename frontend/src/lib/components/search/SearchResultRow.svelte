<script lang="ts">
  import { Badge } from '@media-set/core-ui';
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
    {#each [...new Set(row.sources)] as source (source)}<Badge
        variant="source"
        size="xs"
        text={source}
      />{/each}
    {#if row.cache.kind === 'cached'}<Badge
        variant="success"
        size="xs"
        text={`${row.cache.provider} · cached`}
      />{/if}
  </div>
  <div class="actions">
    <button type="button" onclick={() => (expanded = !expanded)} aria-expanded={expanded}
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
      {#if grabbed === 'error'}<span role="alert" class="grab-error">Grab failed.</span>{/if}
      <button
        type="button"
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
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-glass);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  article:hover {
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-glass));
    border-color: color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
  }
  article.new {
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-glass));
    border-color: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
  }
  strong {
    display: block;
    overflow-wrap: anywhere;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
  }
  .signals,
  .offers,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
    align-items: center;
  }
  .signals {
    font: 12px var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .cached {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-secondary);
  }
  .grab-error {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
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
    border-radius: 8px;
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  button:hover:not(:disabled) {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-hover);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .get {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
  }
  .get:hover:not(:disabled) {
    color: var(--cui-surface-0);
    background: var(--cui-primary);
    border-color: var(--cui-primary);
  }
  .details {
    margin-top: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    overflow-wrap: anywhere;
  }
  @media (max-width: 540px) {
    .get {
      width: 100%;
      min-height: var(--cui-touch-min);
    }
    .actions {
      width: 100%;
    }
  }
</style>
