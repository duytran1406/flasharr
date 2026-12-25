<script lang="ts">
  import { ArrowRight, Settings } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import admin from '$lib/stores/arr-admin.svelte';
  import { humanizeHistoryEvent } from './arrOpsHelpers';

  export type LibraryOpsSection =
    'wanted' | 'queue' | 'history' | 'blocklist' | 'tasks' | 'settings';

  interface Props {
    active: LibraryOpsSection;
  }

  let { active }: Props = $props();

  const context: Record<LibraryOpsSection, string> = {
    wanted: 'Monitored movies and episodes missing a file or waiting for a quality upgrade.',
    queue: 'Transfers waiting for a release hold, downloading or importing into your library.',
    history: 'Review grabs and imports, block failed releases or search again.',
    blocklist: 'Releases excluded from automatic searches.',
    tasks: 'Run scheduled searches, catalog updates and disk scans.',
    settings: 'Configure quality, watchlists, library folders and release delays.',
  };

  const wantedTotal = $derived(admin.wantedMissing.length + admin.wantedCutoff.length);
  const failedHistoryCount = $derived(
    admin.history.filter((h) => humanizeHistoryEvent(h.event_type, h.failed).bucket === 'failed')
      .length,
  );
</script>

<div class="ops-context-banner" role="region" aria-label="Library Operations context">
  <p class="context-copy">{context[active]}</p>

  <div class="context-trailing">
    <div class="live-pills">
      {#if wantedTotal > 0 && active !== 'wanted'}
        <a href={resolve('/arr/wanted')} class="count-pill">
          <span>{wantedTotal} wanted</span>
        </a>
      {/if}
      {#if admin.queue.length > 0 && active !== 'queue'}
        <a href={resolve('/arr/queue')} class="count-pill">
          <span>{admin.queue.length} in queue</span>
        </a>
      {/if}
      {#if failedHistoryCount > 0 && active !== 'history'}
        <a href={resolve('/arr/history')} class="count-pill is-alert">
          <span>{failedHistoryCount} failed</span>
        </a>
      {/if}
      {#if admin.blocklist.length > 0 && active !== 'blocklist'}
        <a href={resolve('/arr/blocklist')} class="count-pill">
          <span>{admin.blocklist.length} blocked</span>
        </a>
      {/if}
    </div>

    <a href={resolve('/settings')} class="settings-bridge-link">
      <Settings size={16} aria-hidden="true" />
      <span>Accounts &amp; integrations</span>
      <ArrowRight size={16} aria-hidden="true" />
    </a>
  </div>
</div>

<style>
  .ops-context-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm) var(--cui-space-lg);
  }
  .context-copy {
    margin: 0;
    flex: 1 1 24rem;
    max-width: 76ch;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .context-trailing,
  .live-pills,
  .settings-bridge-link {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }
  .count-pill,
  .settings-bridge-link {
    display: inline-flex;
    align-items: center;
    min-height: var(--cui-touch-min);
    color: var(--cui-text-secondary);
    text-decoration: none;
    font-size: var(--cui-text-xs);
  }
  .settings-bridge-link :global(svg) {
    color: var(--cui-primary);
  }
  .count-pill.is-alert {
    color: var(--cui-danger);
  }
  @media (hover: hover) {
    a:hover {
      color: var(--cui-primary);
      text-decoration: underline;
    }
  }
</style>
