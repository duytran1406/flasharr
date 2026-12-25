<script lang="ts">
  import { Check, Copy, ExternalLink } from 'lucide-svelte';
  import { Badge, Button, Modal, Tag } from '@media-set/core-ui';
  import { formatBytes } from '$lib/utils/format';
  import {
    formatDebridBadgeCode,
    isOpaquePluginUuid,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';
  import type { RawSearchResult } from '$lib/components/smart-search/resultUtils';
  import type { ProviderKind } from './ProviderGrabModal.svelte';

  interface Props {
    open: boolean;
    provider: ProviderKind;
    file: RawSearchResult | null;
    onClose: () => void;
  }

  let { open, provider, file, onClose }: Props = $props();

  let copiedKey = $state<'url' | 'hash' | null>(null);

  const rawTitle = $derived(String(file?.raw_title ?? file?.name ?? ''));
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
  const debridProvider = $derived(
    file?.debrid_provider ??
      normalizeDebridProviderName(
        file?.origin_provider ?? file?.originProvider ?? file?.provider,
      ) ??
      streamMeta.debridProvider ??
      'TorBox',
  );
  const badgeCode = $derived(
    file?.debrid_badge ?? formatDebridBadgeCode(debridProvider, cached ? 'instant' : 'download'),
  );
  const infoHash = $derived(file?.info_hash ?? file?.infoHash);
  const rawIndexer = $derived(file?.origin_indexer ?? file?.originIndexer ?? file?.indexer ?? null);
  const indexer = $derived.by(() => {
    const base = rawIndexer
      ? rawIndexer
          .split(',')
          .map((item) => item.trim())
          .filter((item) => item.length > 0 && !isOpaquePluginUuid(item))
          .join(' · ')
      : null;
    const ext = file?.extracted_indexer ?? streamMeta.extractedIndexer;
    if (base && ext && !base.toLowerCase().includes(ext.toLowerCase())) return `${base} · ${ext}`;
    return base || ext || null;
  });
  const effectiveSize = $derived(file?.size ?? streamMeta.extractedSizeBytes ?? 0);
  const effectiveSeeders = $derived(file?.seeders ?? streamMeta.extractedSeeders);
  const cleanTitle = $derived(streamMeta.cleanTitle || file?.name || 'Unnamed release');
  const verdict = $derived(file?.verdict ?? null);
  const title = $derived(
    provider === 'fshare'
      ? 'Fshare file detail'
      : provider === 'torbox'
        ? `${debridProvider} detail`
        : 'Torrent detail',
  );
  const accent = $derived(provider === 'torbox' ? 'var(--cui-secondary)' : 'var(--cui-primary)');

  async function copy(text: string, key: 'url' | 'hash') {
    await navigator.clipboard.writeText(text);
    copiedKey = key;
    setTimeout(() => {
      if (copiedKey === key) copiedKey = null;
    }, 2000);
  }
</script>

<Modal {open} {onClose} size="md" {title} {accent} ariaLabel={title}>
  {#if file}
    <div class="detail-body">
      <div class="detail-row">
        <span class="label">Release</span>
        <span class="value mono">{cleanTitle}</span>
      </div>

      <div class="badge-row">
        <Badge
          tone={provider === 'torbox' ? (cached ? 'success' : 'warning') : provider === 'torrent' ? 'info' : 'primary'}
          size="xs"
          text={provider === 'torbox' ? (cached ? `${badgeCode} Instant` : `${badgeCode} Cloud`) : provider.toUpperCase()}
        />
        {#if verdict}
          <Badge
            tone={verdict.accepted ? 'success' : 'danger'}
            size="xs"
            text={verdict.accepted ? `Score ${verdict.total_score >= 0 ? '+' : ''}${verdict.total_score}` : 'Rejected'}
          />
        {/if}
        {#if file.quality}
          <Tag label={String(file.quality).replaceAll('_', ' ')} variant="format" size="xs" />
        {/if}
        {#if file.vietsub}<Tag label="VIETSUB" variant="media" size="xs" />{/if}
        {#if file.vietdub}<Tag label="VIETDUB" variant="media" size="xs" />{/if}
        {#if file.hdr}<Tag label="HDR" variant="format" size="xs" />{/if}
        {#if file.dolby_vision}<Tag label="DV" variant="format" size="xs" />{/if}
        {#each streamMeta.structuredTags as trait (`${trait.category}-${trait.label}`)}
          <Tag label={trait.label} variant="format" size="xs" />
        {/each}
      </div>

      <div class="detail-row">
        <span class="label">Size</span>
        <span class="value mono">{effectiveSize ? formatBytes(effectiveSize) : 'Unknown'}</span>
      </div>
      {#if effectiveSeeders !== undefined && effectiveSeeders !== null}
        <div class="detail-row">
          <span class="label">Swarm</span>
          <span class="value mono">{effectiveSeeders} seed{file.leechers != null ? ` · ${file.leechers} leech` : ''}</span>
        </div>
      {/if}
      {#if indexer}
        <div class="detail-row">
          <span class="label">Indexer</span>
          <span class="value">{indexer}</span>
        </div>
      {/if}
      {#if file.url}
        <div class="detail-row">
          <span class="label">URL</span>
          <span class="value mono url">{file.url}</span>
        </div>
      {/if}
      {#if infoHash}
        <div class="detail-row">
          <span class="label">Info hash</span>
          <div class="inline-copy">
            <span class="value mono muted">{infoHash}</span>
            <Button size="sm" variant="ghost" iconOnly aria-label="Copy hash" onClick={() => void copy(infoHash, 'hash')}>
              {#if copiedKey === 'hash'}<Check size={16} aria-hidden="true" />{:else}<Copy size={16} aria-hidden="true" />{/if}
            </Button>
          </div>
        </div>
        <div class="detail-row">
          <span class="label">Magnet</span>
          <a
            class="magnet-link mono"
            href="magnet:?xt=urn:btih:{infoHash}{file.name ? `&dn=${encodeURIComponent(file.name)}` : ''}"
            target="_blank"
            rel="external noopener noreferrer">Open magnet link</a
          >
        </div>
      {/if}
      {#if verdict && verdict.rejection_reasons.length > 0}
        <div class="detail-row">
          <span class="label">Rejected</span>
          <span class="value danger">{verdict.rejection_reasons.join(' · ')}</span>
        </div>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    {#if file?.url}
      <Button variant="ghost" size="sm" onClick={() => void copy(file!.url!, 'url')}>
        {#if copiedKey === 'url'}<Check size={16} aria-hidden="true" />{:else}<Copy size={16} aria-hidden="true" />{/if}
        {copiedKey === 'url' ? 'Copied' : 'Copy URL'}
      </Button>
      <Button variant="ghost" size="sm" href={file.url} target="_blank" rel="noopener noreferrer">
        <ExternalLink size={16} aria-hidden="true" /> Open
      </Button>
    {/if}
    <Button variant="secondary" size="sm" onClick={onClose}>Close</Button>
  {/snippet}
</Modal>

<style>
  .detail-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .detail-row {
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr);
    gap: var(--cui-space-sm);
    align-items: start;
  }
  .label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .value {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }
  .url,
  .magnet-link {
    color: var(--cui-primary);
  }
  .muted {
    color: var(--cui-text-secondary);
  }
  .danger {
    color: var(--cui-danger);
  }
  .badge-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
    padding-block: var(--cui-space-xxs);
  }
  .inline-copy {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  @media (max-width: 640px) {
    .detail-row {
      grid-template-columns: 1fr;
      gap: 2px;
    }
  }
</style>
