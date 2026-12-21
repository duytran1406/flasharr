<script lang="ts">
  import { ArrowRight, Settings } from 'lucide-svelte';
  /**
   * Unified Library Operations Context & Live Summary Banner (`LibraryOpsNav.svelte`).
   * Complements the top `.ops-subnav` route strip in `+layout.svelte` without
   * duplicating its 6 links: orients the user on the current operational view,
   * surfaces live queue/wanted/failed/blocked counts, and bridges directly to
   * `/settings` for Accounts, Download Engine, Indexers, and Push Alerts.
   */
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { resolve } from '$app/paths';
  import admin from '$lib/stores/arr-admin.svelte';
  import { humanizeHistoryEvent } from './arrOpsHelpers';

  export type LibraryOpsSection =
    'wanted' | 'queue' | 'history' | 'blocklist' | 'tasks' | 'settings';

  interface Props {
    active: LibraryOpsSection;
  }

  let { active }: Props = $props();

  const CONTEXT_BY_SECTION: Record<
    LibraryOpsSection,
    { label: string; icon: string; note: string }
  > = {
    wanted: {
      label: 'Wanted & Quality Upgrades',
      icon: 'playlist_add_check',
      note: 'Monitored Movies & TV episodes waiting for an initial file or a higher-quality Cutoff upgrade.',
    },
    queue: {
      label: 'Activity Queue',
      icon: 'downloading',
      note: 'Live releases currently downloading, waiting in a protocol hold window, or importing into your library.',
    },
    history: {
      label: 'Import History',
      icon: 'history',
      note: 'Audit log of automated grabs, quality upgrades, and failed imports with 1-click Block & Search Again.',
    },
    blocklist: {
      label: 'Blocked Releases',
      icon: 'block',
      note: 'Bad releases skipped by automatic searches so Flasharr never downloads the same broken copy twice.',
    },
    tasks: {
      label: 'Scheduled Tasks',
      icon: 'schedule',
      note: 'Background loops for catalog/RSS checks, Wanted sweeps, release gates, metadata updates, and disk scans.',
    },
    settings: {
      label: 'Media Profiles, Watchlists & Folders',
      icon: 'tune',
      note: 'Quality Profiles, 1-click TRaSH rules, TMDB/Trakt/MDBList watchlists, Library Folders, and Delay Rules.',
    },
  };

  const current = $derived(CONTEXT_BY_SECTION[active]);
  const wantedTotal = $derived(admin.wantedMissing.length + admin.wantedCutoff.length);
  const failedHistoryCount = $derived(
    admin.history.filter((h) => humanizeHistoryEvent(h.event_type, h.failed).bucket === 'failed')
      .length,
  );
</script>

<div class="ops-context-banner bento-card" role="region" aria-label="Library Operations context">
  <div class="context-lead">
    <span class="context-icon"><ShellIcon name={current.icon} /></span>
    <div class="context-copy">
      <h2>{current.label}</h2>
      <span>{current.note}</span>
    </div>
  </div>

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
      <span>Accounts, Download Engine, Indexers &amp; Alerts</span>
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
    gap: var(--cui-space-xs) var(--cui-space-sm);
    padding: var(--cui-space-md);
    border-inline-start: 3px solid var(--cui-primary);
  }

  .context-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
    flex: 1 1 24rem;
  }

  .context-icon {
    display: flex;
    align-self: flex-start;
    padding-block-start: 2px;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .context-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.4;
    color: var(--cui-text-secondary);
    min-width: 0;
    max-width: 76ch;
    overflow-wrap: anywhere;
  }

  .context-copy h2 {
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-xxs);
    font: 600 var(--cui-text-xl)/1.2 var(--cui-font-heading);
  }

  .context-trailing {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .live-pills {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .count-pill {
    display: inline-flex;
    align-items: center;
    min-height: var(--cui-touch-min);
    padding: 2px 9px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .count-pill:hover {
    background: color-mix(in srgb, var(--cui-primary) 20%, var(--cui-surface-2));
  }

  .count-pill.is-alert {
    background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 40%, transparent);
    color: var(--cui-danger);
  }

  .settings-bridge-link {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    text-decoration: none;
  }
  .settings-bridge-link:is(:hover, :focus-visible) {
    color: var(--cui-primary);
  }

  @media (max-width: 640px) {
    .context-trailing {
      width: 100%;
    }
    .live-pills:empty {
      display: none;
    }
    .settings-bridge-link {
      width: 100%;
      justify-content: center;
    }
  }
</style>
