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
    const map = new Map<number, Episode[]>();
    for (const ep of episodes) {
      const list = map.get(ep.season) || [];
      list.push(ep);
      map.set(ep.season, list);
    }
    return map;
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
        onclick={() => toggleSeriesMonitoring(true)}
        disabled={libraryWrite.busy}
      >
        <span class="material-icons">visibility</span>
        Monitor All
      </Button>
      <Button
        variant="ghost"
        onclick={() => toggleSeriesMonitoring(false)}
        disabled={libraryWrite.busy}
      >
        <span class="material-icons">visibility_off</span>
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
              class="season-toggle"
              class:expanded={selectedSeason === season}
              onclick={() => (selectedSeason = selectedSeason === season ? null : season)}
            >
              <span class="material-icons">
                {selectedSeason === season ? 'expand_more' : 'chevron_right'}
              </span>
              Season {season}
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
              {#each episodesBySeason.get(season) || [] as ep (`${ep.season}-${ep.episode}`)}
                <div class="episode-row">
                  <span class="episode-number">E{String(ep.episode).padStart(2, '0')}</span>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => toggleEpisodeMonitoring(ep.season, ep.episode, !ep.monitored)}
                    disabled={libraryWrite.busy}
                  >
                    <span class="material-icons">
                      {ep.monitored ? 'visibility' : 'visibility_off'}
                    </span>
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
    gap: 1.5rem;
  }

  .series-monitor,
  .seasons-section {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .label {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .monitor-actions {
    display: flex;
    gap: 0.5rem;
  }

  .monitor-actions .material-icons {
    font-size: 1rem;
  }

  .season-list {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .season-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.5rem;
    background: var(--cui-surface-elevated, var(--cui-surface-hover));
    border-radius: 6px;
  }

  .season-toggle {
    background: none;
    border: 0;
    color: var(--cui-text-primary, #fff);
    cursor: pointer;
    padding: 0;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.85rem;
    font-weight: 600;
  }

  .season-toggle .material-icons {
    font-size: 1.2rem;
    color: var(--cui-text-tertiary, #64748b);
  }

  .season-actions {
    display: flex;
    gap: 0.4rem;
  }

  .episode-list {
    margin-top: 0.5rem;
    margin-left: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .episode-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.4rem 0.5rem;
    background: var(--cui-surface-base, rgba(0, 0, 0, 0.2));
    border-radius: 4px;
  }

  .episode-number {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.75rem;
    color: var(--cui-text-secondary, #94a3b8);
    font-weight: 600;
  }

  .episode-row .material-icons {
    font-size: 1rem;
  }
</style>
