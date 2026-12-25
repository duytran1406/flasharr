<script lang="ts">
  import { X } from 'lucide-svelte';
  import SmartSearchClearCacheButton from './SmartSearchClearCacheButton.svelte';

  interface Props {
    loading?: boolean;
    title?: string;
    year?: string | number | null;
    context?: string;
    cacheLabel?: string | null;
    canClearCache?: boolean;
    onClearCache?: () => void;
    onClose?: () => void;
  }

  let {
    loading = false,
    title = 'Results',
    year = null,
    context = 'Movie',
    cacheLabel = null,
    canClearCache = false,
    onClearCache,
    onClose,
  }: Props = $props();
</script>

<div class="search-header">
  <div class="header-main">
    <h2 class="modal-title">
      {title}{#if year}
        <span>({year})</span>{/if}
    </h2>
    <p class="modal-subtitle">
      {context} · {loading ? 'Searching configured sources' : cacheLabel || 'Smart Search'}
    </p>
  </div>

  <div class="header-actions">
    {#if !loading && (cacheLabel || (canClearCache && onClearCache))}
      <div class="header-cache-group">
        <span class="cache-pill" class:is-cached={Boolean(cacheLabel)}>
          <span class="cache-dot" aria-hidden="true"></span>
          <span>{cacheLabel || 'Live'}</span>
        </span>
        {#if canClearCache && onClearCache}
          <SmartSearchClearCacheButton iconOnly onClear={onClearCache} label="Hold to clear cache" />
        {/if}
      </div>
    {/if}

    <button
      type="button"
      class="cui-icon-button close-btn"
      onclick={onClose}
      aria-label="Close Smart Search"
    >
      <X size={18} aria-hidden="true" />
    </button>
  </div>
</div>

<style>
  .search-header {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .header-main {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .modal-title {
    margin: 0;
    font-size: 1.2rem;
    line-height: 1.25;
  }
  .modal-subtitle {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .modal-title span {
    color: var(--cui-text-tertiary);
    font-weight: 400;
  }
  .header-actions {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex: none;
  }
  .header-cache-group {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .cache-pill {
    --cp-edge: var(--cui-line-strong);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border: 1px solid var(--cp-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background:
      linear-gradient(135deg, var(--cp-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--cp-edge) 0 4px, transparent 4.3px),
      var(--cui-surface-2);
    background-origin: border-box;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .cache-pill.is-cached {
    --cp-edge: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line-strong));
    color: var(--cui-primary);
  }
  .cache-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-success);
    flex: none;
  }
  .cache-pill.is-cached .cache-dot {
    background: var(--cui-primary);
  }
  .close-btn {
    min-width: 38px;
    min-height: 38px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
  }
  @media (pointer: coarse) {
    .close-btn {
      min-width: 44px;
      min-height: 44px;
    }
  }
  @media (max-width: 640px) {
    .search-header {
      align-items: start;
    }
    .cache-pill {
      display: none;
    }
  }
</style>
