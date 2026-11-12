/** The features this build offers, from `GET /api/capabilities`. */

import { get } from '$lib/api/client';
import type { CapabilitiesResponse } from '$lib/api/generated/CapabilitiesResponse';

export class CapabilitiesStore {
  features = $state<string[]>([]);
  loaded = $state(false);

  async load(): Promise<void> {
    const response = await get<CapabilitiesResponse>('/api/capabilities');
    this.features = response.features;
    this.loaded = true;
  }

  has(feature: string): boolean {
    return this.features.includes(feature);
  }
}

export const capabilities = new CapabilitiesStore();
