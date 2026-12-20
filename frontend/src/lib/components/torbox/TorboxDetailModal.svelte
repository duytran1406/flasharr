<script lang="ts">
  import { Badge, Modal } from '@media-set/core-ui';
  import type { RawSearchResult } from '../smart-search/resultUtils';
  import {
    formatDebridBadgeCode,
    isOpaquePluginUuid,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';

  interface Props {
    open: boolean;
    file: RawSearchResult | null;
    onClose: () => void;
  }

  let { open, file, onClose }: Props = $props();

  function formatSize(bytes: number): string {
    if (!bytes) return '0 B';
    const k = 1024;
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + units[i];
  }

  function cleanOriginLabel(raw?: string | null): string | null {
    if (!raw) return null;
    const cleaned = raw
      .split(',')
      .map((item) => item.trim())
      .filter((item) => item.length > 0 && !isOpaquePluginUuid(item));
    return cleaned.length > 0 ? cleaned.join(' · ') : null;
  }

  function humanizeQuality(raw?: string | null): string | null {
    if (!raw || !raw.trim()) return null;
    return raw.trim().replaceAll('_', ' ');
  }

  const rawTitle = $derived(file?.raw_title ?? file?.name ?? '');
  const streamMeta = $derived(
    parseDebridStreamMeta(
      rawTitle,
      String(file?.origin_provider ?? file?.originProvider ?? file?.provider ?? ''),
    ),
  );

  const cached = $derived(
    file?.cached === true ||
      file?.availability === 'cached' ||
      file?.debrid_cache_state === 'instant' ||
      streamMeta.debridCacheState === 'instant',
  );

  const resolvedProvider = $derived(
    file?.debrid_provider ??
      normalizeDebridProviderName(
        file?.origin_provider ?? file?.originProvider ?? file?.provider,
      ) ??
      streamMeta.debridProvider ??
      'TorBox',
  );

  const badgeCode = $derived(
    file?.debrid_badge ?? formatDebridBadgeCode(resolvedProvider, cached ? 'instant' : 'download'),
  );

  const cleanFilename = $derived(streamMeta.cleanTitle || file?.name || 'Unnamed stream');
  const effectiveSize = $derived(file?.size ?? streamMeta.extractedSizeBytes ?? 0);
  const effectiveSeeders = $derived(file?.seeders ?? streamMeta.extractedSeeders);

  const resolvedIndexer = $derived.by(() => {
    const base = cleanOriginLabel(
      file?.origin_indexer ?? file?.originIndexer ?? file?.indexer ?? null,
    );
    const extracted = file?.extracted_indexer ?? streamMeta.extractedIndexer;
    if (base && extracted && !base.toLowerCase().includes(extracted.toLowerCase())) {
      return `${base} · ${extracted}`;
    }
    return base ?? extracted ?? null;
  });

  const resolvedQuality = $derived(
    humanizeQuality(file?.quality_name ?? file?.qualityName ?? file?.quality) ??
      streamMeta.structuredTags.find((tag) => tag.category === 'resolution')?.label ??
      null,
  );

  const structuredTraits = $derived(streamMeta.structuredTags);
  const downloadRef = $derived(file?.download_ref ?? file?.downloadRef);
  const verdict = $derived(file?.verdict ?? null);
  const hasMultilineRaw = $derived(
    rawTitle.includes('\n') && rawTitle.trim() !== cleanFilename.trim(),
  );
</script>

<Modal {open} {onClose} maxWidth="560px" accent="var(--cui-secondary)" ariaLabel="TorBox detail">
  {#snippet header()}
    <div class="header-title-cluster">
      <span class="material-icons modal-icon" aria-hidden="true">bolt</span>
      <h2 class="modal-title">{resolvedProvider} Stream Inspector</h2>
    </div>
    <button type="button" class="close-btn" onclick={onClose} aria-label="Close">
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  {#if file}
    <div class="detail-body">
      <!-- Top Cache & Release Hero Box -->
      <div class="stream-hero" class:is-cached={cached}>
        <div class="hero-status-row">
          <Badge
            text={cached
              ? `⚡ ${resolvedProvider} · Instant Cached`
              : `☁️ ${resolvedProvider} · Cloud Download`}
            variant={cached ? 'success' : 'info'}
            size="sm"
          />
          {#if badgeCode}
            <span class="badge-code" class:instant={cached}>{badgeCode}</span>
          {/if}
          {#if effectiveSize > 0}
            <span class="size-pill">{formatSize(effectiveSize)}</span>
          {/if}
        </div>

        <p class="clean-filename">{cleanFilename}</p>

        {#if structuredTraits.length > 0}
          <div class="traits-strip" aria-label="Parsed stream quality tags">
            {#each structuredTraits as tag (tag.label)}
              <span
                class="trait-pill"
                class:res={tag.category === 'resolution'}
                class:hdr={tag.category === 'hdr'}
                class:audio={tag.category === 'audio'}
                class:lang={tag.category === 'language'}
              >
                {tag.label}
              </span>
            {/each}
          </div>
        {/if}
      </div>

      <!-- Structured 2-Column Telemetry Grid -->
      <div class="telemetry-grid">
        <div class="telemetry-cell">
          <span class="label">Debrid Service</span>
          <strong class="value">{resolvedProvider}</strong>
        </div>

        <div class="telemetry-cell">
          <span class="label">Transfer Mode</span>
          <strong class="value">
            {cached ? '1..16-Worker Direct HTTPS' : 'Debrid Cloud Swarm Relay'}
          </strong>
        </div>

        {#if resolvedIndexer}
          <div class="telemetry-cell">
            <span class="label">Indexer / Origin</span>
            <strong class="value">{resolvedIndexer}</strong>
          </div>
        {/if}

        {#if resolvedQuality}
          <div class="telemetry-cell">
            <span class="label">Quality Tier</span>
            <strong class="value">{resolvedQuality}</strong>
          </div>
        {/if}

        {#if effectiveSeeders != null || file.leechers != null}
          <div class="telemetry-cell">
            <span class="label">Swarm Health</span>
            <strong class="value mono tabular">
              {#if effectiveSeeders != null}
                <span class="seed">{effectiveSeeders} seeds</span>
              {/if}
              {#if effectiveSeeders != null && file.leechers != null}
                <span> · </span>
              {/if}
              {#if file.leechers != null}
                <span>{file.leechers} peers</span>
              {/if}
            </strong>
          </div>
        {/if}

        {#if verdict}
          <div class="telemetry-cell">
            <span class="label">Profile Verdict</span>
            <strong
              class="value mono tabular"
              class:verdict-ok={verdict.accepted}
              class:verdict-no={!verdict.accepted}
            >
              {verdict.accepted
                ? `Accepted (${verdict.total_score >= 0 ? '+' : ''}${verdict.total_score} pts)`
                : 'Rejected by profile'}
            </strong>
          </div>
        {/if}
      </div>

      {#if hasMultilineRaw}
        <details class="raw-drawer">
          <summary>View original addon stream lines</summary>
          <pre>{rawTitle}</pre>
        </details>
      {/if}

      {#if downloadRef}
        <div class="ref-bar">
          <span>CANDIDATE REF</span>
          <code title={String(downloadRef)}>{downloadRef}</code>
        </div>
      {/if}

      <div class="note" class:cached-note={cached}>
        <span class="material-icons note-icon" aria-hidden="true">
          {cached ? 'offline_bolt' : 'cloud_sync'}
        </span>
        <span>
          {cached
            ? `${resolvedProvider} already holds this release in cache — Flasharr resolves the HTTPS stream server-side for immediate multi-segment download.`
            : `${resolvedProvider} will fetch this release from the peer swarm into cloud storage before streaming over HTTPS.`}
        </span>
      </div>
    </div>
  {/if}
</Modal>

<style>
  .header-title-cluster {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .modal-icon {
    color: var(--cui-secondary);
    font-size: 1.2rem;
  }

  .modal-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .close-btn {
    background: none;
    border: none;
    color: var(--cui-text-secondary);
    cursor: pointer;
    display: flex;
    align-items: center;
    padding: 0.25rem;
    border-radius: var(--cui-radius-sm, 6px);
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .detail-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .stream-hero {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.8rem 0.9rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-1);
  }

  .stream-hero.is-cached {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }

  .hero-status-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .badge-code,
  .size-pill {
    padding: 0.18rem 0.5rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font: 800 0.68rem/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }

  .badge-code.instant {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 34%, var(--cui-glass-border));
  }

  .size-pill {
    margin-left: auto;
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
  }

  .clean-filename {
    margin: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.78rem;
    font-weight: 700;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .traits-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .trait-pill {
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font: 700 0.64rem/1.25 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .trait-pill.res {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
  }

  .trait-pill.hdr {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-0));
  }

  .trait-pill.audio {
    color: var(--cui-info);
    border-color: color-mix(in srgb, var(--cui-info) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-info) 10%, var(--cui-surface-0));
  }

  .trait-pill.lang {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-0));
  }

  .telemetry-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
  }

  .telemetry-cell {
    min-width: 0;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
    display: flex;
    flex-direction: column;
    gap: 0.18rem;
  }

  .label {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .value {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
  }

  .tabular {
    font-variant-numeric: tabular-nums;
  }

  .seed,
  .verdict-ok {
    color: var(--cui-secondary);
  }

  .verdict-no {
    color: var(--cui-danger);
  }

  .raw-drawer {
    padding: 0.45rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-0);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }

  .raw-drawer summary {
    cursor: pointer;
    font-weight: 700;
  }

  .raw-drawer pre {
    margin: 0.45rem 0 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--cui-text-tertiary);
    line-height: 1.4;
  }

  .ref-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    padding: 0.35rem 0.6rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-0);
  }

  .ref-bar span {
    flex-shrink: 0;
    color: var(--cui-text-tertiary);
    font: 800 0.6rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .ref-bar code {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
  }

  .note {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.65rem 0.8rem;
    background: color-mix(in srgb, var(--cui-info) 9%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-info) 28%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    font-size: 0.76rem;
    color: var(--cui-text-secondary);
    line-height: 1.45;
  }

  .note.cached-note {
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .note-icon {
    font-size: 1.05rem;
    color: var(--cui-info);
    flex-shrink: 0;
    margin-top: 1px;
  }

  .cached-note .note-icon {
    color: var(--cui-secondary);
  }

  @media (max-width: 520px) {
    .telemetry-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
