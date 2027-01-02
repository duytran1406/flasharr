<script lang="ts">
  import { CheckCircle2, Loader2, Sparkles, X } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';
  import {
    evolveDubbingTitle,
    formatDubbingApiError,
    type TitleEvolveResult,
  } from '$lib/api/dubbing';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    scopeKey: string | null;
    episodeLabel: string;
    visible: boolean;
    onDismiss: () => void;
    onEvolved?: (result: TitleEvolveResult) => void;
    onViewBible?: () => void;
  }

  let {
    scopeKey,
    episodeLabel,
    visible,
    onDismiss,
    onEvolved,
    onViewBible,
  }: Props = $props();

  let evolving = $state(false);
  let evolveResult = $state<TitleEvolveResult | null>(null);
  let errorMsg = $state<string | null>(null);

  const diffSummary = $derived.by(() => {
    if (!evolveResult) return null;
    const d = evolveResult.diff ?? {};
    const parts: string[] = [];
    if (typeof d.characters_added === 'number' && d.characters_added > 0) {
      parts.push(`+${d.characters_added} characters`);
    }
    if (typeof d.glossary_added === 'number' && d.glossary_added > 0) {
      parts.push(`+${d.glossary_added} glossary terms`);
    }
    if (typeof d.honorifics_added === 'number' && d.honorifics_added > 0) {
      parts.push(`+${d.honorifics_added} honorific pairs`);
    }
    const base =
      parts.length > 0
        ? parts.join(', ')
        : `Scanned ${evolveResult.mined_count ?? 0} new VI episode(s)`;
    if (typeof d.locked_preserved === 'number' && d.locked_preserved > 0) {
      return `${base} · Preserved ${d.locked_preserved} locked item(s)`;
    }
    return base;
  });

  async function handleEvolve() {
    if (!scopeKey || evolving) return;
    evolving = true;
    errorMsg = null;
    try {
      const res = await evolveDubbingTitle(scopeKey, {
        use_flasharr: true,
        include_approved_generated: true,
      });
      evolveResult = res;
      if (res.cooldown_active) {
        toasts.info('Bible was updated recently (cooldown active).');
      } else {
        toasts.success('Series Bible updated from new VI subtitle.');
      }
      onEvolved?.(res);
    } catch (err) {
      errorMsg = formatDubbingApiError(err, 'Could not update Series Bible.');
      toasts.error(errorMsg);
    } finally {
      evolving = false;
    }
  }
</script>

{#if visible && scopeKey}
  <div
    class="sync-banner"
    class:is-done={Boolean(evolveResult)}
    role="status"
    aria-live="polite"
    data-testid="subtitle-bible-sync-banner"
  >
    <div class="sync-copy">
      {#if evolveResult}
        <CheckCircle2 size={16} class="sync-icon-ok" aria-hidden="true" />
        <div class="sync-text">
          <strong>Series Bible updated</strong>
          <span>{diffSummary}</span>
        </div>
      {:else}
        <Sparkles size={16} class="sync-icon" aria-hidden="true" />
        <div class="sync-text">
          <strong>Saved new .vi.srt for {episodeLabel}</strong>
          <span>Downloaded VI subtitle for {episodeLabel}. Sync into Series Bible so Dubarr learns names &amp; honorifics? (Skipping still runs Gate 0 at dub/sub time.)</span>
          {#if errorMsg}
            <span class="sync-err">{errorMsg}</span>
          {/if}
        </div>
      {/if}
    </div>

    <div class="sync-actions">
      {#if evolveResult}
        {#if onViewBible}
          <Button variant="ghost" size="sm" onclick={onViewBible}>
            View Bible
          </Button>
        {/if}
        <button type="button" class="dismiss-btn" onclick={onDismiss} aria-label="Dismiss notification">
          <X size={15} aria-hidden="true" />
        </button>
      {:else}
        <Button
          variant="primary"
          size="sm"
          loading={evolving}
          onclick={handleEvolve}
        >
          {#if evolving}
            <Loader2 size={14} class="spin" aria-hidden="true" />
          {:else}
            <Sparkles size={14} aria-hidden="true" />
          {/if}
          Evolve Bible
        </Button>
        <Button variant="ghost" size="sm" disabled={evolving} onclick={onDismiss}>
          Later
        </Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .sync-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 14px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
  }

  .sync-banner.is-done {
    border-color: color-mix(in srgb, var(--cui-success) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-success) 10%, var(--cui-surface-2));
  }

  .sync-copy {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    flex: 1;
    min-width: 220px;
  }

  .sync-copy :global(.sync-icon) {
    color: var(--cui-primary);
    flex-shrink: 0;
    margin-top: 2px;
  }

  .sync-copy :global(.sync-icon-ok) {
    color: var(--cui-success);
    flex-shrink: 0;
    margin-top: 2px;
  }

  .sync-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .sync-text strong {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
  }

  .sync-err {
    color: var(--cui-danger);
  }

  .sync-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .dismiss-btn {
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 4px;
    display: inline-flex;
  }

  .dismiss-btn:hover {
    color: var(--cui-text-primary);
  }
</style>
