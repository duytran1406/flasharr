<script lang="ts">
  /**
   * One release group row (search-results-screen.md section 6).
   * Shows name, quality badges, size/seeders/cache, source chips,
   * and inline grab feedback. "Details" expands the row in place.
   */
  import type { ResultRow } from '$lib/stores/search.reducer';
  import { byteStyles, formatBytes } from '$lib/utils/format';
  import type { CoverageDto } from '$lib/api/generated/CoverageDto';

  interface Props {
    row: ResultRow;
    grabbed: 'sent' | 'duplicate' | 'error' | undefined;
    busy: boolean;
    onGrab: (candidate: string) => void;
  }

  const { row, grabbed, busy, onGrab }: Props = $props();

  let expanded = $state(false);

  const qualityLabel = $derived(qualityName(row.quality));
  const sizeLabel = $derived(row.size_bytes != null ? formatBytes(row.size_bytes, byteStyles.results) : null);
  const cacheLabel = $derived(cacheText(row));

  function qualityName(q: number): string {
    if (q >= 2160) return '4K';
    if (q >= 1080) return '1080p';
    if (q >= 720)  return '720p';
    if (q >= 576)  return '576p';
    if (q >= 480)  return '480p';
    return `${q}p`;
  }

  function cacheText(r: ResultRow): string | null {
    if (r.cache.kind === 'cached') return `${r.cache.provider} ✓`;
    if (r.cache.kind === 'not_cached') return null;
    return null;
  }

  function coverageLabel(c: CoverageDto): string | null {
    if (c.kind === 'season_pack') return `SEASON PACK · S${String(c.season).padStart(2, '0')}`;
    if (c.kind === 'episodes') {
      if (c.episodes.length === 1) return `S${String(c.season).padStart(2, '0')}E${String(c.episodes[0]).padStart(2, '0')}`;
      return `S${String(c.season).padStart(2, '0')} · ${c.episodes.length} eps`;
    }
    if (c.kind === 'multi_season') return `Seasons ${c.seasons.join(', ')}`;
    return null;
  }

  const covLabel = $derived(coverageLabel(row.coverage));

  /** The first candidate id is used to send the grab (spec §6: grab by candidate id). */
  const firstCandidate = $derived(row.candidates[0] ?? null);

  function handleGrab() {
    if (firstCandidate) onGrab(firstCandidate);
  }
</script>

<div class="row" class:row-new={row.new} aria-label={row.name}>
  <div class="row-main">
    <div class="row-name">
      <span class="name">{row.name}</span>
      <div class="badges">
        <span class="badge badge-quality">{qualityLabel}</span>
        {#if sizeLabel}<span class="badge">{sizeLabel}</span>{/if}
        {#if row.seeders != null}<span class="badge">{row.seeders} ✦</span>{/if}
        {#if cacheLabel}<span class="badge badge-cache">{cacheLabel}</span>{/if}
        {#if covLabel}<span class="badge badge-cov">{covLabel}</span>{/if}
      </div>
    </div>

    <div class="row-actions">
      <div class="chips">
        {#each row.sources as src (src)}
          <span class="chip">{src.toUpperCase()}</span>
        {/each}
      </div>

      <div class="btns">
        <button
          type="button"
          class="btn-secondary"
          onclick={() => (expanded = !expanded)}
          aria-expanded={expanded}
        >
          {expanded ? 'Hide' : 'Details'}
        </button>

        {#if grabbed === 'sent'}
          <span class="grab-ok">Sent to downloads</span>
        {:else if grabbed === 'duplicate'}
          <span class="grab-ok">Already downloading</span>
        {:else if grabbed === 'error'}
          <button type="button" class="btn-primary" onclick={handleGrab} disabled={busy}>
            Retry
          </button>
        {:else}
          <button
            type="button"
            class="btn-primary"
            onclick={handleGrab}
            disabled={busy || !firstCandidate}
            aria-busy={busy}
          >
            {busy ? '…' : 'Get'}
          </button>
        {/if}
      </div>
    </div>
  </div>

  {#if expanded}
    <div class="row-detail">
      <div class="detail-row"><span class="detail-label">Sources</span> {row.sources.join(', ')}</div>
      {#if row.size_bytes != null}
        <div class="detail-row"><span class="detail-label">Size</span> {formatBytes(row.size_bytes, byteStyles.results)}</div>
      {/if}
      {#if row.seeders != null}
        <div class="detail-row"><span class="detail-label">Seeders</span> {row.seeders}</div>
      {/if}
      <div class="detail-row"><span class="detail-label">Cache</span>
        {row.cache.kind === 'cached' ? row.cache.provider + ' (cached)' : row.cache.kind}
      </div>
      {#if row.coverage.kind === 'episodes'}
        <div class="detail-row">
          <span class="detail-label">Episodes</span>
          S{String(row.coverage.season).padStart(2,'0')}: {row.coverage.episodes.map((e) => `E${String(e).padStart(2,'0')}`).join(', ')}
        </div>
      {:else if row.coverage.kind === 'season_pack'}
        <div class="detail-row">
          <span class="detail-label">Season pack</span> Season {row.coverage.season}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .row {
    position: relative;
    padding: 10px 12px;
    border-bottom: 1px solid var(--cui-line, rgba(255,255,255,0.08));
    transition: background 0.15s;
  }
  .row:last-child { border-bottom: none; }
  .row-new::before {
    content: '';
    position: absolute;
    left: 0; top: 0; bottom: 0;
    width: 3px;
    background: var(--cui-primary, #00f3ff);
    animation: fade-edge 2.5s ease forwards;
  }
  @keyframes fade-edge {
    0%   { opacity: 1; }
    70%  { opacity: 1; }
    100% { opacity: 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .row-new::before { animation: none; opacity: 0; }
  }

  .row-main {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 8px;
  }
  .row-name { flex: 1 1 0; min-width: 0; }
  .name {
    display: block;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--cui-fg, #e2e8f0);
    overflow-wrap: break-word;
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 4px;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 6px;
    border-radius: 3px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    background: var(--cui-panel-2, rgba(255,255,255,0.07));
    color: var(--cui-fg-2, #94a3b8);
  }
  .badge-quality { background: rgba(0,243,255,0.12); color: var(--cui-primary, #00f3ff); }
  .badge-cache   { background: rgba(34,197,94,0.14); color: var(--cui-success, #22c55e); }
  .badge-cov     { background: rgba(255,183,0,0.12); color: #ffb700; }

  .row-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; }
  .chip {
    padding: 2px 7px;
    border-radius: 10px;
    border: 1px solid var(--cui-primary, #00f3ff);
    color: var(--cui-primary, #00f3ff);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
  }
  .btns { display: flex; align-items: center; gap: 6px; }
  .btn-secondary {
    padding: 4px 10px;
    border-radius: 4px;
    border: 1px solid var(--cui-line-2, rgba(255,255,255,0.14));
    background: transparent;
    color: var(--cui-fg-2, #94a3b8);
    font-size: 12px;
    cursor: pointer;
  }
  .btn-primary {
    padding: 4px 12px;
    border-radius: 4px;
    border: none;
    background: var(--cui-primary, #00f3ff);
    color: #000;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    letter-spacing: 0.04em;
  }
  .btn-primary:disabled { opacity: 0.5; cursor: not-allowed; }
  .btn-secondary:hover:not(:disabled) { border-color: var(--cui-primary, #00f3ff); color: var(--cui-fg, #e2e8f0); }
  .grab-ok {
    font-size: 12px;
    color: var(--cui-success, #22c55e);
    font-weight: 600;
  }

  .row-detail {
    margin-top: 8px;
    padding: 8px 10px;
    background: var(--cui-panel-2, rgba(255,255,255,0.04));
    border-radius: 4px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--cui-fg-2, #94a3b8);
  }
  .detail-row { display: flex; gap: 8px; }
  .detail-label { color: var(--cui-fg-3, #718096); min-width: 60px; font-weight: 500; }

  @media (max-width: 540px) {
    .row-actions { width: 100%; }
    .btns .btn-primary { flex: 1; }
  }
</style>
