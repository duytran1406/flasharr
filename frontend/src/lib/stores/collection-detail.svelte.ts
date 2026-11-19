import { get } from '$lib/api/client';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';

export class CollectionDetailStore {
  page = $state<DiscoveryPageDto | null>(null);
  loading = $state(true);
  error = $state<string | null>(null);

  async load(tmdbId: string): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      this.page = await get<DiscoveryPageDto>(`/api/discovery/collection/${tmdbId}`);
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load collection';
      this.page = null;
    } finally {
      this.loading = false;
    }
  }

  reset(): void {
    this.page = null;
    this.loading = true;
    this.error = null;
  }
}

export const collectionDetail = new CollectionDetailStore();