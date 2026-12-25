<script lang="ts">
  import { Ban, History, LockOpen, ShieldCheck, Zap } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import { episodeKey, formatHistoryEvent, formatWantedStatus } from '$lib/services/libraryCrud';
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
  const uid = $props.id();
  let activeFilter = $state<ActivityFilterTab>('all');
  const tabs = $derived([
    { key: 'all', label: 'All' },
    { key: 'history', label: `History (${controller.history.length})` },
    { key: 'blocklist', label: `Blocklist (${controller.blocklist.length})` },
    { key: 'wanted', label: `Automation (${activeWanted.length})` },
  ] as const);

  $effect(() => {
    if (activeFilter === 'wanted' && !activeWanted.length) activeFilter = 'all';
  });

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
</script>

<div class="cui-tabs" role="tablist" aria-label="Filter title activity">
  {#each tabs as tab (tab.key)}
    {#if tab.key !== 'wanted' || activeWanted.length}
      <button
        type="button"
        role="tab"
        id="{uid}-{tab.key}"
        data-act-tab={tab.key}
        aria-selected={activeFilter === tab.key}
        aria-controls="{uid}-activity"
        tabindex={activeFilter === tab.key ? 0 : -1}
        onclick={() => (activeFilter = tab.key)}>{tab.label}</button
      >
    {/if}
  {/each}
  <TabIndicator active={activeFilter} />
</div>

<div
  class="activity-stack"
  id="{uid}-activity"
  role="tabpanel"
  aria-labelledby="{uid}-{activeFilter}"
  tabindex="0"
>
  {#if showWanted}
    <section aria-label="Active automation jobs for this title">
      <div class="section-head">
        <h3>Automation</h3>
      </div>

      <div class="row-list">
        {#each activeWanted as job (job.id)}
          {@const status = formatWantedStatus(job.state, job.reason)}
          {@const epTag = targetLabel(job.season_number, job.episode_number)}
          <div class="activity-row">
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
                  <span>Hold expires {formatDateTime(job.hold_until_ms)}</span>
                {/if}
              </div>
              {#if job.last_error}
                <p class="error-note">{job.last_error}</p>
              {/if}
            </div>

            {#if job.state === 'held'}
              <Button
                variant="secondary"
                loading={controller.actingWantedId === job.id}
                disabled={controller.actingWantedId !== null}
                title="Bypass the delay hold timer and start downloading this release immediately"
                onclick={() => handleGrabHeld(job.id)}
                ><Zap size={18} aria-hidden="true" />
                Grab Now
              </Button>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if showHistory}
    <section aria-label="Release grab and import history">
      <div class="section-head">
        <h3>Release history</h3>
        {#if !inModal}
          <a href={resolve('/arr/history')} class="cui-button" data-variant="ghost"
            >All Library History</a
          >
        {/if}
      </div>

      {#if controller.history.length === 0}
        <div class="empty-row">
          <History size={18} aria-hidden="true" />
          <p>No grabs, imports, or upgrades recorded for this title yet.</p>
        </div>
      {:else}
        <div class="row-list">
          {#each controller.history as entry (entry.id)}
            {@const evt = formatHistoryEvent(entry.event_type)}
            {@const epTag = targetLabel(entry.season_number, entry.episode_number)}
            <div class="activity-row">
              <div class="row-main">
                <div class="row-badges">
                  <Badge variant={entry.failed ? 'danger' : evt.tone} size="xs">{evt.label}</Badge>
                  {#if entry.failed && evt.tone !== 'danger'}<span class="error-note">Failed</span
                    >{/if}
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
                    <span title={entry.file_path}>{entry.file_path}</span>
                  {/if}
                  {#if entry.message}
                    <span>{entry.message}</span>
                  {/if}
                </div>
              </div>

              {#if entry.event_type !== 'deleted' && entry.event_type !== 'ignored'}
                <Button
                  variant="ghost"
                  loading={controller.actingHistoryId === entry.id}
                  disabled={controller.actingHistoryId !== null}
                  title="Block this release. Automatic replacement requires Auto-Grab in settings."
                  onclick={() => handleBlockAndRetry(entry.id)}
                  ><Ban size={18} aria-hidden="true" />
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
    <section aria-label="Blocked releases for this title">
      <div class="section-head">
        <h3>Blocked releases</h3>
        {#if !inModal}
          <a href={resolve('/arr/blocklist')} class="cui-button" data-variant="ghost"
            >Library Blocklist</a
          >
        {/if}
      </div>

      {#if controller.blocklist.length === 0}
        <div class="empty-row">
          <ShieldCheck size={18} aria-hidden="true" />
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
                    <span>{item.reason}</span>
                  {/if}
                </div>
              </div>

              <Button
                variant="secondary"
                loading={controller.actingBlocklistId === item.id}
                disabled={controller.actingBlocklistId !== null}
                onclick={() => handleUnblock(item.id)}
                ><LockOpen size={18} aria-hidden="true" />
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
    display: grid;
    gap: var(--cui-space-lg);
    margin-block-start: var(--cui-space-lg);
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
  }
  .section-head,
  .activity-row,
  .empty-row,
  .row-badges,
  .row-sub {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .section-head {
    justify-content: space-between;
    padding-block-end: var(--cui-space-xs);
  }
  h3 {
    margin: 0;
    font: 700 var(--cui-text-xl)/1.3 var(--cui-font-heading);
  }
  .activity-row,
  .empty-row {
    min-height: var(--cui-row-height);
    padding-block: var(--cui-space-sm);
    border-block-start: 1px solid var(--cui-line);
    gap: var(--cui-space-sm);
  }
  .row-main {
    flex: 1 1 20rem;
    min-width: 0;
    display: grid;
    gap: var(--cui-space-xxs);
  }
  .row-badges,
  .row-sub {
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }
  .row-sub,
  .empty-row {
    color: var(--cui-text-secondary);
  }
  .target-chip,
  .score-chip {
    font-family: var(--cui-font-mono);
  }
  .release-title {
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  .error-note {
    color: var(--cui-danger);
  }
</style>
