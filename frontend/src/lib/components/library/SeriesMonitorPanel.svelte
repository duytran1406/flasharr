<script lang="ts">
  import {
    BellRing,
    ListChecks,
    CirclePause,
    ChevronDown,
    ChevronRight,
    Eye,
    EyeOff,
    Search,
  } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import { isFutureEpisode, libraryActions } from '$lib/services/libraryCrud';

  /**
   * Series, season and episode monitoring controls for `/library/series/[id]`.
   */
  export interface MonitorEpisodeItem {
    season: number;
    episode: number;
    title?: string;
    hasFile?: boolean;
    airDate?: bigint | number | null;
    monitored?: boolean;
  }

  interface Props {
    seriesId: number | bigint;
    seriesTitle?: string;
    seriesMonitored?: boolean;
    seasons?: number[];
    episodes?: MonitorEpisodeItem[];
    onRefresh?: () => void;
  }

  let {
    seriesId,
    seriesTitle = 'Series',
    seriesMonitored = true,
    seasons = [],
    episodes = [],
    onRefresh,
  }: Props = $props();

  let expandedSeason = $state<number | null>(null);
  let busy = $state(false);
  let localEpMonitored = $state<Record<string, boolean>>({});
  let localSeasonMonitored = $state<Record<number, boolean>>({});

  const numericId = $derived(Number(seriesId));

  const episodesBySeason = $derived.by(() => {
    const grouped: Record<number, MonitorEpisodeItem[] | undefined> = {};
    for (const ep of episodes) {
      const list = grouped[ep.season] ?? [];
      list.push(ep);
      grouped[ep.season] = list;
    }
    return grouped;
  });

  function epKey(season: number, episode: number): string {
    return `${season}:${episode}`;
  }

  function isEpMonitored(ep: MonitorEpisodeItem): boolean {
    const k = epKey(ep.season, ep.episode);
    if (k in localEpMonitored) return localEpMonitored[k];
    if (ep.season in localSeasonMonitored) return localSeasonMonitored[ep.season];
    return ep.monitored ?? seriesMonitored;
  }

  async function setSeriesMonitor(monitored: boolean) {
    if (busy) return;
    busy = true;
    const ok = await libraryActions.setAutoGrab('series', numericId, monitored, seriesTitle);
    if (ok) {
      localSeasonMonitored = {};
      localEpMonitored = {};
      onRefresh?.();
    }
    busy = false;
  }

  async function monitorMissingSeasonsOnly() {
    if (busy) return;
    busy = true;
    for (const sn of seasons) {
      const list = episodesBySeason[sn] ?? [];
      const hasMissing = list.some((e) => !e.hasFile && !isFutureEpisode(e.airDate));
      await libraryActions.monitor(
        numericId,
        { scope: 'season', season: sn, episode: null, monitored: hasMissing },
        `Season ${sn}`,
      );
      localSeasonMonitored = { ...localSeasonMonitored, [sn]: hasMissing };
    }
    onRefresh?.();
    busy = false;
  }

  async function setSeasonMonitor(season: number, monitored: boolean) {
    if (busy) return;
    busy = true;
    const ok = await libraryActions.monitor(
      numericId,
      { scope: 'season', season, episode: null, monitored },
      `Season ${season}`,
    );
    if (ok) {
      localSeasonMonitored = { ...localSeasonMonitored, [season]: monitored };
      const nextEp = { ...localEpMonitored };
      for (const ep of episodesBySeason[season] ?? []) {
        delete nextEp[epKey(season, ep.episode)];
      }
      localEpMonitored = nextEp;
      onRefresh?.();
    }
    busy = false;
  }

  async function setEpisodeMonitor(ep: MonitorEpisodeItem, monitored: boolean) {
    if (busy) return;
    const code = `S${String(ep.season).padStart(2, '0')}E${String(ep.episode).padStart(2, '0')}`;
    busy = true;
    const ok = await libraryActions.monitor(
      numericId,
      { scope: 'episode', season: ep.season, episode: ep.episode, monitored },
      code,
    );
    if (ok) {
      localEpMonitored = { ...localEpMonitored, [epKey(ep.season, ep.episode)]: monitored };
      onRefresh?.();
    }
    busy = false;
  }

  async function searchSeason(season: number) {
    if (busy) return;
    busy = true;
    await libraryActions.search(
      'series',
      numericId,
      { target: 'season', season, episode: null },
      `${seriesTitle} Season ${season}`,
    );
    busy = false;
  }
</script>

<section class="monitor-panel" aria-label="Season and episode monitoring">
  <div class="mp-head">
    <div class="mp-copy">
      <h3>Season &amp; Episode Monitoring</h3>
      <p>Choose which seasons or individual episodes Flasharr tracks for automatic downloads.</p>
    </div>
    <div class="mp-presets">
      <Button variant="ghost" size="sm" onclick={() => setSeriesMonitor(true)} disabled={busy}>
        <BellRing size={16} aria-hidden="true" /> Monitor All
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={monitorMissingSeasonsOnly}
        disabled={busy || seasons.length === 0}
      >
        <ListChecks size={16} aria-hidden="true" /> Missing Seasons Only
      </Button>
      <Button variant="ghost" size="sm" onclick={() => setSeriesMonitor(false)} disabled={busy}>
        <CirclePause size={16} aria-hidden="true" /> Pause All
      </Button>
    </div>
  </div>

  {#if seasons.length > 0}
    <div class="mp-seasons">
      {#each seasons as season (season)}
        {@const list = episodesBySeason[season] ?? []}
        {@const withFile = list.filter((e) => e.hasFile).length}
        {@const isOpen = expandedSeason === season}
        <div class="mp-season-card">
          <div class="mp-season-row">
            <button
              type="button"
              class="mp-season-toggle"
              aria-expanded={isOpen}
              onclick={() => (expandedSeason = isOpen ? null : season)}
            >
              {#if isOpen}<ChevronDown size={18} aria-hidden="true" />{:else}<ChevronRight
                  size={18}
                  aria-hidden="true"
                />{/if}
              <span class="mp-season-name">Season {String(season).padStart(2, '0')}</span>
              <Badge
                variant={withFile === list.length && list.length > 0 ? 'success' : 'default'}
                size="xs"
              >
                {withFile}/{list.length} on disk
              </Badge>
            </button>

            <div class="mp-season-actions">
              <Button
                variant="ghost"
                size="sm"
                onclick={() => setSeasonMonitor(season, true)}
                disabled={busy}
              >
                <Eye size={16} aria-hidden="true" /> Monitor
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => setSeasonMonitor(season, false)}
                disabled={busy}
              >
                <EyeOff size={16} aria-hidden="true" /> Pause
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => searchSeason(season)}
                disabled={busy}
              >
                <Search size={16} aria-hidden="true" /> Auto-Search
              </Button>
            </div>
          </div>

          {#if isOpen && list.length > 0}
            <div class="mp-ep-list">
              {#each list as ep (`${ep.season}:${ep.episode}`)}
                {@const code = `S${String(ep.season).padStart(2, '0')}E${String(ep.episode).padStart(2, '0')}`}
                {@const mon = isEpMonitored(ep)}
                {@const upcoming = !ep.hasFile && isFutureEpisode(ep.airDate)}
                <div class="mp-ep-row">
                  <span class="mp-ep-code">{code}</span>
                  <span class="mp-ep-title">{ep.title || 'TBA'}</span>
                  <Badge
                    variant={ep.hasFile ? 'success' : upcoming ? 'primary' : 'default'}
                    size="xs"
                  >
                    {ep.hasFile ? 'On disk' : upcoming ? 'Upcoming' : 'Missing'}
                  </Badge>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => setEpisodeMonitor(ep, !mon)}
                    disabled={busy}
                    aria-label="{mon ? 'Pause monitoring for' : 'Monitor'} {code}"
                  >
                    {#if mon}<Eye size={16} aria-hidden="true" />{:else}<EyeOff
                        size={16}
                        aria-hidden="true"
                      />{/if}
                    {mon ? 'Monitored' : 'Paused'}
                  </Button>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .monitor-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-surface);
  }
  .mp-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }
  .mp-copy h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .mp-copy p {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .mp-presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .mp-seasons {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .mp-season-card {
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-surface);
  }
  .mp-season-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
  }
  .mp-season-toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: 36px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    cursor: pointer;
  }
  .mp-season-toggle :global(svg) {
    color: var(--cui-primary);
  }
  .mp-season-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .mp-ep-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0 var(--cui-space-sm) var(--cui-space-sm);
  }
  .mp-ep-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 6px var(--cui-space-xs);
    background: var(--cui-surface-2);
    border: 1px solid color-mix(in srgb, var(--cui-line) 55%, transparent);
  }
  .mp-ep-code {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }
  .mp-ep-title {
    flex: 1;
    min-width: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
