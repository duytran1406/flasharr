import { get } from '$lib/api/client';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';

export class MovieDetailStore {
  detail = $state<DiscoveryDetailDto | null>(null);
  similar = $state<DiscoveryPageDto | null>(null);
  recommended = $state<DiscoveryPageDto | null>(null);
  loading = $state(true);
  error = $state<string | null>(null);

  async load(tmdbId: string): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const [detail, similar, recommended] = await Promise.all([
        get<DiscoveryDetailDto>(`/api/discovery/movie/${tmdbId}`),
        get<DiscoveryPageDto>(`/api/discovery/related/movie/${tmdbId}?list=similar`).catch(() => null),
        get<DiscoveryPageDto>(`/api/discovery/related/movie/${tmdbId}?list=recommended`).catch(() => null),
      ]);
      this.detail = detail;
      this.similar = similar;
      this.recommended = recommended;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load movie';
      this.detail = null;
      this.similar = null;
      this.recommended = null;
    } finally {
      this.loading = false;
    }
  }

  reset(): void {
    this.detail = null;
    this.similar = null;
    this.recommended = null;
    this.loading = true;
    this.error = null;
  }
}

export const movieDetail = new MovieDetailStore();