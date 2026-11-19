import { get } from '$lib/api/client';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';

export class TvDetailStore {
  detail = $state<DiscoveryDetailDto | null>(null);
  episodes = $state<SeriesDetailDto | null>(null);
  similar = $state<DiscoveryPageDto | null>(null);
  recommended = $state<DiscoveryPageDto | null>(null);
  loading = $state(true);
  error = $state<string | null>(null);

  async load(tvdbId: string): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const [detail, similar, recommended] = await Promise.all([
        get<DiscoveryDetailDto>(`/api/discovery/series/${tvdbId}`),
        get<DiscoveryPageDto>(`/api/discovery/related/series/${tvdbId}?list=similar`).catch(() => null),
        get<DiscoveryPageDto>(`/api/discovery/related/series/${tvdbId}?list=recommended`).catch(() => null),
      ]);
      this.detail = detail;
      this.similar = similar;
      this.recommended = recommended;

      // Load episodes if in library
      if (detail.item.library) {
        try {
          this.episodes = await get<SeriesDetailDto>(`/api/library/series/${detail.item.library.library_id}`);
        } catch {
          this.episodes = null;
        }
      }
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load series';
      this.detail = null;
      this.similar = null;
      this.recommended = null;
      this.episodes = null;
    } finally {
      this.loading = false;
    }
  }

  reset(): void {
    this.detail = null;
    this.episodes = null;
    this.similar = null;
    this.recommended = null;
    this.loading = true;
    this.error = null;
  }
}

export const tvDetail = new TvDetailStore();