import { get } from '$lib/api/client';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';

export class MovieDetailStore {
  detail = $state<DiscoveryDetailDto | null>(null);
  /** `/api/discovery/related` serves the similar list only (M7-1). */
  related = $state<DiscoveryPageDto | null>(null);
  loading = $state(true);
  error = $state<string | null>(null);

  async load(tmdbId: string): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const [detail, related] = await Promise.all([
        get<DiscoveryDetailDto>(`/api/discovery/movie/${tmdbId}`),
        get<DiscoveryPageDto>(`/api/discovery/related/movie/${tmdbId}`).catch(() => null),
      ]);
      this.detail = detail;
      this.related = related;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load movie';
      this.detail = null;
      this.related = null;
    } finally {
      this.loading = false;
    }
  }

  reset(): void {
    this.detail = null;
    this.related = null;
    this.loading = true;
    this.error = null;
  }
}

export const movieDetail = new MovieDetailStore();