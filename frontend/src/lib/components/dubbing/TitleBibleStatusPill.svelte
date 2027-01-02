<script lang="ts">
  import { BookOpen, Loader2, RefreshCw, Sparkles, TriangleAlert } from 'lucide-svelte';
  import type {
    DubbingTitleBible,
    TitleSubtitleArchiveItem,
  } from '$lib/api/dubbing';

  interface Props {
    scopeKey: string | null;
    bible?: DubbingTitleBible | Record<string, unknown> | null;
    subtitles?: TitleSubtitleArchiveItem[];
    loading?: boolean;
    evolving?: boolean;
    compact?: boolean;
    onEvolve?: () => void;
    onViewBible?: () => void;
  }

  let {
    scopeKey,
    bible = null,
    subtitles = [],
    loading = false,
    evolving = false,
    compact = false,
    onEvolve,
    onViewBible,
  }: Props = $props();

  const viSubtitles = $derived(
    subtitles.filter((item) => String(item.lang ?? '').trim().toLowerCase() === 'vi'),
  );
  const minedCount = $derived(
    viSubtitles.filter((item) => Boolean(item.mined_into_bible)).length,
  );
  const totalViCount = $derived(viSubtitles.length);
  const unminedCount = $derived(Math.max(0, totalViCount - minedCount));

  const statusKind = $derived.by<'loading' | 'grounded' | 'tmdb' | 'none'>(() => {
    if (loading) return 'loading';
    if (minedCount > 0) return 'grounded';
    const rawSource = String(
      (bible as Record<string, unknown> | null)?.source ??
        (bible as Record<string, unknown> | null)?.grounding_source ??
        '',
    )
      .trim()
      .toLowerCase();
    if (rawSource.includes('subtitle')) return 'grounded';
    if (bible && Object.keys(bible).length > 0) return 'tmdb';
    return 'none';
  });

  const labelText = $derived.by(() => {
    if (statusKind === 'loading') return 'Bible: Checking…';
    if (statusKind === 'grounded') {
      return totalViCount > 0
        ? `Bible: Subtitle-Grounded · ${minedCount}/${totalViCount} VI eps`
        : 'Bible: Subtitle-Grounded';
    }
    if (statusKind === 'tmdb') return 'Bible: TMDB Fallback';
    return 'Bible: Not Initialized';
  });
</script>

{#if scopeKey}
  <div
    class="bible-pill-strip"
    class:is-compact={compact}
    class:is-grounded={statusKind === 'grounded'}
    class:is-tmdb={statusKind === 'tmdb'}
    aria-live="polite"
    data-testid="title-bible-status-pill"
  >
    <span class="pill-badge">
      {#if statusKind === 'loading'}
        <Loader2 size={13} class="spin" aria-hidden="true" />
      {:else if statusKind === 'grounded'}
        <Sparkles size={13} aria-hidden="true" />
      {:else if statusKind === 'tmdb'}
        <TriangleAlert size={13} aria-hidden="true" />
      {:else}
        <BookOpen size={13} aria-hidden="true" />
      {/if}
      <span class="pill-text">{labelText}</span>
    </span>

    {#if onEvolve}
      <button
        type="button"
        class="pill-action"
        disabled={evolving || loading}
        onclick={onEvolve}
        data-testid="bible-pill-evolve-btn"
      >
        {#if evolving}
          <Loader2 size={12} class="spin" aria-hidden="true" />
          <span>Evolving…</span>
        {:else if unminedCount > 0}
          <RefreshCw size={12} aria-hidden="true" />
          <span>Evolve (+{unminedCount} new VI)</span>
        {:else if statusKind === 'tmdb'}
          <RefreshCw size={12} aria-hidden="true" />
          <span>Rescan Subs</span>
        {:else}
          <RefreshCw size={12} aria-hidden="true" />
          <span>Evolve</span>
        {/if}
      </button>
    {/if}

    {#if onViewBible}
      <button type="button" class="pill-link" onclick={onViewBible}>
        View Bible
      </button>
    {/if}
  </div>
{/if}

<style>
  .bible-pill-strip {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 4px 10px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .bible-pill-strip.is-compact {
    padding: 2px 8px;
    gap: 6px;
  }

  .bible-pill-strip.is-grounded {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .bible-pill-strip.is-tmdb {
    border-color: color-mix(in srgb, var(--cui-warning) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning) 10%, var(--cui-surface-2));
    color: var(--cui-warning);
  }

  .pill-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }

  .pill-action,
  .pill-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border: 1px solid currentColor;
    background: transparent;
    color: inherit;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 0.16s ease;
  }

  .pill-action:hover:not(:disabled),
  .pill-link:hover:not(:disabled) {
    background: color-mix(in srgb, currentColor 14%, transparent);
  }

  .pill-action:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .pill-link {
    border-color: transparent;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  :global(.spin) {
    animation: pill-spin 1s linear infinite;
  }

  @keyframes pill-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pill-action,
    .pill-link {
      transition: none;
    }
    :global(.spin) {
      animation: none;
    }
  }
</style>
