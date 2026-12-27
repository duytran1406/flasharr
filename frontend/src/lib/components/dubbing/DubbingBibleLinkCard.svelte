<script lang="ts">
  import { BookOpen, ChevronRight } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import { ApiError } from '$lib/api/errors';
  import {
    canonicalScopeKey,
    dubbingVoicesBibleHref,
    fetchDubbingTitle,
  } from '$lib/api/dubbing';
  import { capabilities } from '$lib/stores/capabilities.svelte';

  interface Props {
    mediaType: 'tv' | 'movie';
    tmdbId: number | null;
    title: string;
    fromPath: string;
  }

  let { mediaType, tmdbId, title, fromPath }: Props = $props();

  const scopeKey = $derived(canonicalScopeKey(mediaType, tmdbId));
  const canDub = $derived(capabilities.has('dubbing'));
  const href = $derived(
    scopeKey ? dubbingVoicesBibleHref({ scopeKey, title, from: fromPath }) : null,
  );

  type ProbeState =
    | { kind: 'idle' }
    | { kind: 'ready'; mapped: number; total: number }
    | { kind: 'missing' };

  let probe = $state<ProbeState>({ kind: 'idle' });
  let lastProbedKey = '';

  $effect(() => {
    if (!canDub || !scopeKey) {
      probe = { kind: 'idle' };
      return;
    }
    if (lastProbedKey === scopeKey) return;
    lastProbedKey = scopeKey;
    const target = scopeKey;
    let cancelled = false;
    void fetchDubbingTitle(target)
      .then((data) => {
        if (cancelled) return;
        const roster = Array.isArray(data.roster) ? data.roster : [];
        const total = roster.length;
        const mapped = roster.filter((r) => Boolean(r?.voice_id?.trim())).length;
        probe = { kind: 'ready', mapped, total };
      })
      .catch((err) => {
        if (cancelled) return;
        if (err instanceof ApiError && err.status === 404) {
          probe = { kind: 'missing' };
        } else {
          probe = { kind: 'idle' };
        }
      });
    return () => {
      cancelled = true;
    };
  });
</script>

{#if canDub && href && scopeKey}
  <section class="dub-bible-link bento-card" aria-label="Dubarr Voices and Series Bible">
    <div class="dbl-head">
      <div class="dbl-title">
        <BookOpen size={16} aria-hidden="true" />
        <span>Voices &amp; Series Bible</span>
      </div>
      {#if probe.kind === 'ready'}
        <Badge
          tone={probe.total > 0 && probe.mapped >= probe.total ? 'success' : 'warning'}
          size="xs"
        >
          {probe.total > 0 ? `Bible Ready · ${probe.mapped}/${probe.total} cast` : 'Bible Ready'}
        </Badge>
      {:else if probe.kind === 'missing'}
        <Badge tone="neutral" size="xs">Not initialized</Badge>
      {/if}
    </div>
    <p class="dbl-meta mono">{scopeKey}</p>
    <a class="dbl-action cui-button" data-variant="secondary" href={href}>
      <span>Voices &amp; Series Bible</span>
      <ChevronRight size={15} aria-hidden="true" />
    </a>
  </section>
{/if}

<style>
  .dub-bible-link {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
  }
  .dbl-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .dbl-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .dbl-meta {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .dbl-action {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    text-decoration: none;
  }
</style>
