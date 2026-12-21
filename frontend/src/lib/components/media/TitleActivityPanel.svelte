<script lang="ts">
  import { Ban, History, LockOpen, ShieldCheck, Zap } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import { episodeKey, formatHistoryEvent, formatWantedStatus } from './libraryCrud';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  export type ActivityFilterTab = 'all' | 'history' | 'blocklist' | 'wanted';

  interface Props {
    controller: LibraryTitleController;
    inModal?: boolean;
    onChanged?: () => void;
  }

  let { controller, inModal = false, onChanged }: Props = $props();

  const isSeries = $derived(controller.kind === 'series');
  const activeWanted = $derived(
    controller.wanted.filter((w) => w.state !== 'paused' || w.last_error),
  );
  let activeFilter = $state<ActivityFilterTab>('all');

  const showWanted = $derived(
    activeWanted.length > 0 && (activeFilter === 'all' || activeFilter === 'wanted'),
  );
  const showHistory = $derived(activeFilter === 'all' || activeFilter === 'history');
  const showBlocklist = $derived(activeFilter === 'all' || activeFilter === 'blocklist');

  function formatDateTime(ms: number | null | undefined): string {
    if (typeof ms !== 'number' || !Number.isFinite(ms) || ms <= 0) return 'Never';
    return new Date(ms).toLocaleString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    });
  }

  function targetLabel(season: number | null, episode: number | null): string | null {
    if (!isSeries || season === null) return null;
    if (episode !== null) return episodeKey(season, episode);
    return `Season ${String(season).padStart(2, '0')}`;
  }

  async function handleBlockAndRetry(historyId: number) {
    if (await controller.markHistoryFailed(historyId)) {
      onChanged?.();
    }
  }

  async function handleUnblock(blocklistId: number) {
    if (await controller.unblockRelease(blocklistId)) {
      onChanged?.();
    }
  }

  async function handleGrabHeld(wantedId: number) {
    if (await controller.grabHeldWanted(wantedId)) {
      onChanged?.();
    }
  }

  const visibleTabs = $derived<ActivityFilterTab[]>(
    activeWanted.length > 0
      ? ['all', 'history', 'blocklist', 'wanted']
      : ['all', 'history', 'blocklist'],
  );

  function handleFilterKeydown(e: KeyboardEvent, current: ActivityFilterTab) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    const list = visibleTabs;
    const idx = list.indexOf(current);
    const nextIdx =
      e.key === 'Home'
        ? 0
        : e.key === 'End'
          ? list.length - 1
          : e.key === 'ArrowRight'
            ? (idx + 1) % list.length
            : (idx - 1 + list.length) % list.length;
    const next = list[nextIdx];
    activeFilter = next;
    const container = (e.currentTarget as HTMLElement).parentElement;
    queueMicrotask(() => {
      container?.querySelector<HTMLButtonElement>(`[data-act-tab="${next}"]`)?.focus();
    });
  }
</script>

<div class="activity-stack">
  <div class="filter-bar">
    <div class="filter-tabs" role="tablist" aria-label="Filter title activity">
      <button
        type="button"
        role="tab"
        data-act-tab="all"
        aria-selected={activeFilter === 'all'}
        tabindex={activeFilter === 'all' ? 0 : -1}
        class="filter-tab"
        class:active={activeFilter === 'all'}
        onclick={() => (activeFilter = 'all')}
        onkeydown={(e) => handleFilterKeydown(e, 'all')}
      >
        All
      </button>
      <button
        type="button"
        role="tab"
        data-act-tab="history"
        aria-selected={activeFilter === 'history'}
        tabindex={activeFilter === 'history' ? 0 : -1}
        class="filter-tab"
        class:active={activeFilter === 'history'}
        onclick={() => (activeFilter = 'history')}
        onkeydown={(e) => handleFilterKeydown(e, 'history')}
      >
        History ({controller.history.length})
      </button>
      <button
        type="button"
        role="tab"
        data-act-tab="blocklist"
        aria-selected={activeFilter === 'blocklist'}
        tabindex={activeFilter === 'blocklist' ? 0 : -1}
        class="filter-tab"
        class:active={activeFilter === 'blocklist'}
        onclick={() => (activeFilter = 'blocklist')}
        onkeydown={(e) => handleFilterKeydown(e, 'blocklist')}
      >
        Blocklist ({controller.blocklist.length})
      </button>
      {#if activeWanted.length > 0}
        <button
          type="button"
          role="tab"
          data-act-tab="wanted"
          aria-selected={activeFilter === 'wanted'}
          tabindex={activeFilter === 'wanted' ? 0 : -1}
          class="filter-tab"
          class:active={activeFilter === 'wanted'}
          onclick={() => (activeFilter = 'wanted')}
          onkeydown={(e) => handleFilterKeydown(e, 'wanted')}
        >
          Automation ({activeWanted.length})
        </button>
      {/if}
    </div>
  </div>

  {#if showWanted}
    <section
      class="activity-card"
      class:in-modal={inModal}
      class:glass-panel={!inModal}
      aria-label="Active automation jobs for this title"
    >
      <div class="card-head">
        <h3>Automation &amp; Wanted Status</h3>
        <Badge variant="primary" size="xs">{activeWanted.length} tracked</Badge>
      </div>

      <div class="row-list">
        {#each activeWanted as job (job.id)}
          {@const status = formatWantedStatus(job.state, job.reason)}
          {@const epTag = targetLabel(job.season_number, job.episode_number)}
          <div class="activity-row" class:is-held={job.state === 'held'}>
            <div class="row-main">
              <div class="row-badges">
                <Badge variant={status.tone} size="xs">{status.label}</Badge>
                {#if epTag}
                  <span class="target-chip">{epTag}</span>
                {/if}
              </div>
              <div class="row-sub">
                <span>Last searched: {formatDateTime(job.last_searched_at)}</span>
                {#if job.hold_until_ms}
                  <span>· Hold expires {formatDateTime(job.hold_until_ms)}</span>
                {/if}
              </div>
              {#if job.last_error}
                <p class="error-note">{job.last_error}</p>
              {/if}
            </div>

            {#if job.state === 'held'}
              <Button
                size="sm"
                variant="primary"
                loading={controller.actingWantedId === job.id}
                disabled={controller.actingWantedId !== null}
                title="Bypass the delay hold timer and start downloading this release immediately"
                onclick={() => handleGrabHeld(job.id)}
                ><Zap size={16} aria-hidden="true" />
                Grab Now
              </Button>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if showHistory}
    <section
      class="activity-card"
      class:in-modal={inModal}
      class:glass-panel={!inModal}
      aria-label="Release grab and import history"
    >
      <div class="card-head">
        <h3>Release History</h3>
        <div class="head-right">
          <Badge variant="default" size="xs">
            {controller.history.length}
            {controller.history.length === 1 ? 'event' : 'events'}
          </Badge>
          {#if !inModal}
            <a href={resolve('/arr/history')} class="ops-link">All Library History →</a>
          {/if}
        </div>
      </div>

      {#if controller.history.length === 0}
        <div class="empty-box">
          <History size={16} aria-hidden="true" />
          <p>No grabs, imports, or upgrades recorded for this title yet.</p>
        </div>
      {:else}
        <div class="row-list">
          {#each controller.history as entry (entry.id)}
            {@const evt = formatHistoryEvent(entry.event_type)}
            {@const epTag = targetLabel(entry.season_number, entry.episode_number)}
            <div class="activity-row" class:is-failed={entry.failed}>
              <div class="row-main">
                <div class="row-badges">
                  <Badge variant={evt.tone} size="xs">{evt.label}</Badge>
                  {#if epTag}
                    <span class="target-chip">{epTag}</span>
                  {/if}
                  {#if entry.quality_name}
                    <Badge variant="quality" size="xs">{entry.quality_name}</Badge>
                  {/if}
                  {#if entry.score !== null && entry.score !== 0}
                    <span class="score-chip">
                      {entry.score > 0 ? '+' : ''}{entry.score} pts
                    </span>
                  {/if}
                </div>

                <div class="release-title" title={entry.release_title}>{entry.release_title}</div>

                <div class="row-sub">
                  <span>{formatDateTime(entry.created_at)}</span>
                  {#if entry.file_path}
                    <span class="sub-path" title={entry.file_path}>· {entry.file_path}</span>
                  {/if}
                  {#if entry.message}
                    <span>· {entry.message}</span>
                  {/if}
                </div>
              </div>

              {#if entry.event_type !== 'deleted' && entry.event_type !== 'ignored'}
                <Button
                  size="sm"
                  variant="ghost"
                  loading={controller.actingHistoryId === entry.id}
                  disabled={controller.actingHistoryId !== null}
                  title="Block this release. Automatic replacement requires Auto-Grab in settings."
                  onclick={() => handleBlockAndRetry(entry.id)}
                  ><Ban size={16} aria-hidden="true" />
                  Block &amp; Search Again
                </Button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  {#if showBlocklist}
    <section
      class="activity-card"
      class:in-modal={inModal}
      class:glass-panel={!inModal}
      aria-label="Blocked releases for this title"
    >
      <div class="card-head">
        <h3>Blocked Releases (Blocklist)</h3>
        <div class="head-right">
          <Badge variant={controller.blocklist.length > 0 ? 'warning' : 'default'} size="xs">
            {controller.blocklist.length} blocked
          </Badge>
          {#if !inModal}
            <a href={resolve('/arr/blocklist')} class="ops-link">Library Blocklist →</a>
          {/if}
        </div>
      </div>

      {#if controller.blocklist.length === 0}
        <div class="empty-box">
          <ShieldCheck size={16} aria-hidden="true" />
          <p>No releases are blocked for this title.</p>
        </div>
      {:else}
        <div class="row-list">
          {#each controller.blocklist as item (item.id)}
            <div class="activity-row">
              <div class="row-main">
                <div class="row-badges">
                  <Badge variant="danger" size="xs">Blocked</Badge>
                  {#if item.quality_name}
                    <Badge variant="quality" size="xs">{item.quality_name}</Badge>
                  {/if}
                </div>
                <div class="release-title" title={item.release_title}>{item.release_title}</div>
                <div class="row-sub">
                  <span>{formatDateTime(item.created_at)}</span>
                  {#if item.reason}
                    <span>· {item.reason}</span>
                  {/if}
                </div>
              </div>

              <Button
                size="sm"
                variant="secondary"
                loading={controller.actingBlocklistId === item.id}
                disabled={controller.actingBlocklistId !== null}
                onclick={() => handleUnblock(item.id)}
                ><LockOpen size={16} aria-hidden="true" />
                Unblock
              </Button>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .activity-stack {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .filter-tabs {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 3px;
    padding: 3px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }
  .filter-tab {
    min-height: 34px;
    padding: 0 0.8rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.04em;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .filter-tab:hover:not(.active) {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }
  .filter-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
    color: var(--cui-primary);
  }
  .activity-card {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    padding: 1.15rem 1.25rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
  }
  .activity-card.in-modal {
    padding: 0.95rem 1.05rem;
    background: var(--cui-surface-2);
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 1rem;
  }
  .card-head h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .head-right {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }
  .ops-link {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }
  @media (hover: hover) {
    .ops-link:hover {
      text-decoration: underline;
    }
  }
  .ops-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .empty-box {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 0.9rem 1rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-size: 0.82rem;
  }
  .empty-box :global(svg) {
    font-size: 18px;
    color: var(--cui-text-tertiary);
  }
  .empty-box p {
    margin: 0;
  }
  .row-list {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .activity-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.8rem 0.95rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .activity-row.is-failed {
    border-color: color-mix(in srgb, var(--cui-danger) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-surface-1));
  }
  .activity-row.is-held {
    border-color: color-mix(in srgb, var(--cui-gold) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 6%, var(--cui-surface-1));
  }
  .row-main {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .row-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .target-chip,
  .score-chip {
    padding: 2px 7px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-text-secondary);
  }
  .release-title {
    font-family: var(--cui-font-mono);
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .row-sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .sub-path {
    max-width: min(420px, 100%);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .error-note {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }
</style>
