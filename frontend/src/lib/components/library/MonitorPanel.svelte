<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { MonitorRequest } from '$lib/api/generated/MonitorRequest';

  /**
   * Props for MonitorPanel component.
   * @property seriesId - Series library ID
   * @property seasons - Array of season numbers
   * @property episodes - Array of episodes with season/episode numbers
   * @property onRefresh - Callback to refresh data after changes
   */
  interface Episode {
    season: number;
    episode: number;
    monitored?: boolean;
  }

  interface Props {
    seriesId: number | bigint;
    seasons?: number[];
    episodes?: Episode[];
    onRefresh?: () => void;
  }

  let { seriesId, seasons = [], episodes = [], onRefresh }: Props = $props();

  let selectedSeason = $state<number | null>(null);

  const episodesBySeason = $derived.by(() => {
    const grouped: Record<number, Episode[] | undefined> = {};
    for (const ep of episodes) {
      const list = grouped[ep.season] ?? [];
      list.push(ep);
      grouped[ep.season] = list;
    }
    return grouped;
  });

  async function toggleSeriesMonitoring(monitored: boolean) {
    const body: MonitorRequest = {
      scope: 'series',
      season: null,
      episode: null,
      monitored,
    };
    const result = await libraryWrite.setMonitored(seriesId, body);
    if (result && onRefresh) onRefresh();
  }

  async function toggleSeasonMonitoring(season: number, monitored: boolean) {
    const body: MonitorRequest = {
      scope: 'season',
      season,
      episode: null,
      monitored,
    };
    const result = await libraryWrite.setMonitored(seriesId, body);
    if (result && onRefresh) onRefresh();
  }

  async function toggleEpisodeMonitoring(season: number, episode: number, monitored: boolean) {
    const body: MonitorRequest = {
      scope: 'episode',
      season,
      episode,
      monitored,
    };
    const result = await libraryWrite.setMonitored(seriesId, body);
    if (result && onRefresh) onRefresh();
  }
</script>

<div class="monitor-panel">
  <div class="series-monitor">
    <span class="label">Series Monitoring</span>
    <div class="monitor-actions">
      <Button
        variant="ghost"
        size="sm"
        icon="visibility"
        onclick={() => toggleSeriesMonitoring(true)}
        disabled={libraryWrite.busy}
      >
        Monitor All
      </Button>
      <Button
        variant="ghost"
        size="sm"
        icon="visibility_off"
        onclick={() => toggleSeriesMonitoring(false)}
        disabled={libraryWrite.busy}
      >
        Unmonitor All
      </Button>
    </div>
  </div>

  {#if seasons.length > 0}
    <div class="seasons-section">
      <span class="label">Seasons</span>
      <div class="season-list">
        {#each seasons as season (season)}
          <div class="season-row">
            <button
              type="button"
              class="season-toggle"
              class:expanded={selectedSeason === season}
              aria-expanded={selectedSeason === season}
              onclick={() => (selectedSeason = selectedSeason === season ? null : season)}
            >
              <span class="material-icons" aria-hidden="true">
                {selectedSeason === season ? 'expand_more' : 'chevron_right'}
              </span>
              <span>Season {season}</span>
            </button>
            <div class="season-actions">
              <Button
                variant="ghost"
                size="sm"
                onclick={() => toggleSeasonMonitoring(season, true)}
                disabled={libraryWrite.busy}
              >
                Monitor
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => toggleSeasonMonitoring(season, false)}
                disabled={libraryWrite.busy}
              >
                Unmonitor
              </Button>
            </div>
          </div>

          {#if selectedSeason === season}
            <div class="episode-list">
              {#each episodesBySeason[season] ?? [] as ep (`${ep.season}-${ep.episode}`)}
                {@const code = `S${String(ep.season).padStart(2, '0')}E${String(ep.episode).padStart(2, '0')}`}
                <div class="episode-row">
                  <span class="episode-number">{code}</span>
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={ep.monitored ? 'visibility' : 'visibility_off'}
                    onclick={() => toggleEpisodeMonitoring(ep.season, ep.episode, !ep.monitored)}
                    disabled={libraryWrite.busy}
                    title={ep.monitored ? `Unmonitor ${code}` : `Monitor ${code}`}
                  >
                    {ep.monitored ? 'Monitored' : 'Unmonitored'}
                  </Button>
                </div>
              {/each}
            </div>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .monitor-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
  }

  .series-monitor,
  .seasons-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }

  .monitor-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .season-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .season-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .season-toggle {
    background: none;
    border: 0;
    color: var(--cui-text-primary);
    cursor: pointer;
    padding: 0;
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .season-toggle .material-icons {
    font-size: 1.2rem;
    color: var(--cui-primary);
  }

  .season-actions {
    display: flex;
    gap: var(--cui-space-xxs);
  }

  .episode-list {
    margin-top: var(--cui-space-xxs);
    margin-left: var(--cui-space-md);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .episode-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .episode-number {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
    font-weight: 700;
  }
</style>
